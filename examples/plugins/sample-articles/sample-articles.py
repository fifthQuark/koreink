#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Sample Articles, an example Kore Ink plugin (docs/21-writing-plugins.md).

Kore Ink starts this program, writes one JSON request per line to its standard input and reads
one JSON reply per line from its standard output. Standard error goes to Kore Ink's log.
"""
import json
import sys

ARTICLES = {
    "spring": {"title": "Spring Tides", "author": "R. Lane",
               "html": "<p>Twice a month the sun and the moon pull together, and the tide runs "
                       "higher and lower than at any other time.</p>"},
    "neap": {"title": "Neap Tides", "author": "R. Lane",
             "html": "<p>Between the spring tides the pulls work against each other, and the "
                     "water barely rises.</p>"},
}


def send(obj):
    """One reply: one line of JSON, flushed at once."""
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def item(key):
    a = ARTICLES[key]
    return {"id": key, "type": "article", "title": a["title"], "author": a["author"],
            "lang": "en"}


def answer(msg):
    method = msg.get("method")
    if method == "hello":
        return {"name": "Sample Articles", "version": "1.0"}
    if method == "setup":
        return {}  # nothing to ask: no fields means set up
    if method == "list":
        if msg.get("folder") is None:  # the top of the source: one folder
            return {"items": [{"id": "tides", "type": "folder", "title": "Tides"}],
                    "next": None}
        if msg["folder"] == "tides":
            return {"title": "Tides", "items": [item(k) for k in ARTICLES], "next": None}
        raise LookupError(msg["folder"])
    if method == "search":
        words = msg.get("query", "").lower()
        found = [item(k) for k, a in ARTICLES.items() if words in a["title"].lower()]
        return {"items": found, "next": None}
    if method == "content":
        a = ARTICLES.get(msg.get("item"))
        if a is None:
            raise LookupError(msg.get("item"))
        # An article: Kore Ink cleans the HTML and packs it into an EPUB.
        return {"article": {"title": a["title"], "author": a["author"], "html": a["html"]},
                "keep": "temporary"}
    if method == "cancel":
        return None  # nothing runs long enough to stop
    raise NotImplementedError(method)


for line in sys.stdin:
    try:
        msg = json.loads(line)
    except ValueError:
        continue  # not a request: ignore it
    i = msg.get("id")
    try:
        ok = answer(msg)
        if ok is not None:
            send({"id": i, "ok": ok})
    except LookupError:
        send({"id": i, "error": {"kind": "not_found", "message": "There is no such item."}})
    except NotImplementedError:
        send({"id": i, "error": {"kind": "unsupported", "message": "Not offered here."}})
