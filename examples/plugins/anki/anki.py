#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Anki cards for Kore Ink's reader plugin protocol."""

import csv
import hashlib
import json
import os
import re
import sys
import tempfile
from pathlib import Path

DEFAULT_DECKS = ["Reading", "Language"]
CARDS_FILE = "cards.json"
PENDING_FILE = "pending.json"
BOOK_FILE = "book.json"
EXPORT_FILE = "anki-cards.csv"


class Failure(Exception):
    def __init__(self, kind, message):
        super().__init__(message)
        self.kind = kind
        self.message = message


def text(value, limit=4096):
    if not isinstance(value, str):
        return ""
    return value[:limit]


def send(value):
    sys.stdout.write(json.dumps(value, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def load_json(path, default):
    try:
        with path.open(encoding="utf-8") as stream:
            return json.load(stream)
    except FileNotFoundError:
        return default
    except (OSError, ValueError) as error:
        raise Failure("other", "Could not read saved Anki data.") from error


def atomic_write(path, writer):
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary = tempfile.mkstemp(prefix="." + path.name + ".", dir=path.parent)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8", newline="") as stream:
            writer(stream)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
    except Exception:
        try:
            os.unlink(temporary)
        except OSError:
            pass
        raise


def write_json(path, value):
    def write(stream):
        json.dump(value, stream, ensure_ascii=False)
        stream.write("\n")

    atomic_write(path, write)


def remove_file(path):
    try:
        path.unlink()
    except FileNotFoundError:
        pass


def load_cards(data_dir):
    value = load_json(data_dir / CARDS_FILE, [])
    if not isinstance(value, list) or not all(isinstance(card, dict) for card in value):
        raise Failure("other", "Could not read saved Anki cards.")
    return value


def load_object(path):
    value = load_json(path, {})
    if not isinstance(value, dict):
        raise Failure("other", "Could not read saved Anki data.")
    return value


class Folders:
    def __init__(self, message):
        dirs = message.get("dirs")
        if not isinstance(dirs, dict):
            dirs = {}
        download = text(dirs.get("download"), 4096) or text(message.get("dir"), 4096)
        download = download or os.getcwd()
        data = text(dirs.get("data"), 4096) or os.environ.get("KOREINK_PLUGIN_DATA", "")
        self.data = Path(data or download)
        self.download = Path(download)


folders = None


def book_details(message):
    result = {}
    sources = [message]
    nested = message.get("book")
    if isinstance(nested, dict):
        sources.append(nested)
    for source in sources:
        for key in ("title", "author", "language", "identifier", "fingerprint"):
            value = text(source.get(key), 2048)
            if value:
                result[key] = value
        if "language" not in result:
            language = text(source.get("lang"), 100)
            if language:
                result["language"] = language
    return result


def current_book(data_dir):
    return load_object(data_dir / BOOK_FILE)


def deck_names(cards):
    decks = list(DEFAULT_DECKS)
    for card in cards:
        deck = text(card.get("deck"), 200).strip()
        if deck and deck not in decks:
            decks.append(deck)
    return decks


def card_form(pending, cards):
    deck = text(pending.get("deck"), 200) or DEFAULT_DECKS[0]
    return {
        "panel": {
            "kind": "form",
            "title": "New Anki card",
            "fields": [
                {"id": "front", "label": "Front", "type": "text", "value": text(pending.get("front"), 65536)},
                {"id": "back", "label": "Back", "type": "text", "value": text(pending.get("back"), 262144)},
                {"id": "deck", "label": "Deck", "type": "choice", "value": deck, "options": deck_names(cards)},
            ],
            "button": "Save",
        }
    }


def begin_card(message):
    place = text(message.get("place"), 20) or "selection"
    front = text(message.get("text"), 65536) or text(message.get("word"), 1000)
    if not front.strip():
        raise Failure("other", "Select text or look up a word first.")
    word = text(message.get("word"), 1000)
    if place == "lookup" and not word:
        word = front
    back = text(message.get("definition") if place == "lookup" else message.get("sentence"), 262144)
    if not back:
        back = text(message.get("definition"), 262144) or text(message.get("sentence"), 262144)
    if not back:
        before = text(message.get("before"), 65536)
        after = text(message.get("after"), 65536)
        if before or after:
            back = " ".join(part for part in (before, front, after) if part)
    book = current_book(folders.data)
    book.update(book_details(message))
    pending = {
        "front": front,
        "back": back,
        "deck": DEFAULT_DECKS[0],
        "word": word,
        "start": text(message.get("start"), 4096),
        "end": text(message.get("end"), 4096),
        "chapter": text(message.get("chapter"), 2048),
        "book": book,
    }
    write_json(folders.data / PENDING_FILE, pending)
    return card_form(pending, load_cards(folders.data))


def card_id(pending, front):
    book = pending.get("book")
    if not isinstance(book, dict):
        book = {}
    identity = {
        "book": book,
        "chapter": text(pending.get("chapter"), 2048),
        "start": text(pending.get("start"), 4096),
        "end": text(pending.get("end"), 4096),
        "front": front,
    }
    encoded = json.dumps(identity, ensure_ascii=False, sort_keys=True).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def save_card(message):
    pending = load_object(folders.data / PENDING_FILE)
    if not pending:
        raise Failure("other", "Select text or look up a word first.")
    values = message.get("values")
    if not isinstance(values, dict):
        values = {}
    front = text(values.get("front"), 65536).strip()
    if not front:
        raise Failure("other", "Front is required.")
    back = text(values.get("back"), 262144)
    deck = text(values.get("deck"), 200).strip() or DEFAULT_DECKS[0]
    card = {
        "id": card_id(pending, front),
        "front": front,
        "back": back,
        "deck": deck,
        "book": pending.get("book") if isinstance(pending.get("book"), dict) else {},
        "chapter": text(pending.get("chapter"), 2048),
        "start": text(pending.get("start"), 4096),
        "end": text(pending.get("end"), 4096),
    }
    cards = load_cards(folders.data)
    for index, existing in enumerate(cards):
        if existing.get("id") == card["id"]:
            cards[index] = card
            break
    else:
        cards.append(card)
    write_json(folders.data / CARDS_FILE, cards)
    remove_file(folders.data / PENDING_FILE)
    marks = []
    if card["start"] and card["end"]:
        marks.append({"start": card["start"], "end": card["end"], "style": "underline"})
    elif text(pending.get("word"), 1000):
        marks.append({"word": text(pending.get("word"), 1000), "style": "underline"})
    return {
        "marks": marks,
        "panel": {"kind": "message", "text": "Saved to Anki cards. Export them from the book menu."},
    }


def message_panel(message):
    return {"panel": {"kind": "message", "text": message}}


def make_menu():
    cards = load_cards(folders.data)
    return {
        "panel": {
            "kind": "choice",
            "title": "Anki cards (%d saved)" % len(cards),
            "options": [
                {"id": "export", "label": "Export cards to CSV"},
                {"id": "list", "label": "Show saved cards"},
            ],
        }
    }


def tag(value, limit=200):
    return re.sub(r"\s+", "_", text(value, limit)).strip() or "unknown"


def card_tags(card):
    tags = ["deck_" + tag(card.get("deck", DEFAULT_DECKS[0]))]
    book = card.get("book")
    if isinstance(book, dict) and text(book.get("title"), 2048):
        tags.append("book_" + tag(book.get("title"), 200))
    if text(card.get("chapter"), 2048):
        tags.append("chapter_" + tag(card.get("chapter"), 200))
    return " ".join(tags)


def export_cards(cards):
    if not cards:
        return message_panel("No saved cards yet. Select text or look up a word first.")
    target = folders.download / EXPORT_FILE

    def write(stream):
        writer = csv.writer(stream)
        writer.writerow(["Front", "Back", "Tags"])
        for card in cards:
            writer.writerow([
                text(card.get("front"), 65536),
                text(card.get("back"), 262144),
                card_tags(card),
            ])

    atomic_write(target, write)
    return message_panel("Exported cards to %s." % EXPORT_FILE)


def show_cards(cards):
    if not cards:
        return message_panel("No saved cards yet.")
    return {
        "panel": {
            "kind": "list",
            "title": "Saved Anki cards",
            "items": [
                {"id": text(card.get("id"), 512), "label": text(card.get("front"), 1000), "note": text(card.get("deck"), 200)}
                for card in cards[:200]
                if text(card.get("id"), 512)
            ],
        }
    }


def show_card(card):
    book = card.get("book")
    parts = [text(card.get("front"), 65536), text(card.get("back"), 262144)]
    if isinstance(book, dict) and text(book.get("title"), 2048):
        parts.append("Book: " + text(book.get("title"), 2048))
    return {
        "panel": {
            "kind": "text",
            "title": text(card.get("deck"), 200) or "Anki card",
            "text": "\n\n".join(part for part in parts if part)[: 256 * 1024],
        }
    }


def choose_card(message):
    choice = text(message.get("choice"), 512)
    cards = load_cards(folders.data)
    if choice == "export":
        return export_cards(cards)
    if choice == "list":
        return show_cards(cards)
    for card in cards:
        if choice and choice == text(card.get("id"), 512):
            return show_card(card)
    raise Failure("not_found", "That card is no longer saved.")


def reader_event(message):
    event = text(message.get("event"), 50)
    if event == "book_opened":
        details = book_details(message)
        if details:
            write_json(folders.data / BOOK_FILE, details)
    elif event == "book_closed":
        remove_file(folders.data / BOOK_FILE)
    return {}


def answer(message):
    global folders
    method = text(message.get("method"), 50)
    if method == "hello":
        folders = Folders(message)
        return {"name": "Anki", "version": "1.0"}
    if folders is None:
        folders = Folders(message)
    if method == "setup":
        return {}
    if method == "button":
        button = text(message.get("button"), 100)
        if button == "add":
            return begin_card(message)
        if button == "make":
            return make_menu()
        raise Failure("unsupported", "Not offered here.")
    if method == "form":
        return save_card(message)
    if method == "choose":
        return choose_card(message)
    if method == "reader_event":
        return reader_event(message)
    if method == "cancel":
        return None
    raise Failure("unsupported", "Not offered here.")


for line in sys.stdin:
    try:
        message = json.loads(line)
    except (TypeError, ValueError):
        continue
    if not isinstance(message, dict):
        continue
    try:
        result = answer(message)
    except Failure as error:
        send({"id": message.get("id"), "error": {"kind": error.kind, "message": error.message}})
    except Exception:
        send({"id": message.get("id"), "error": {"kind": "other", "message": "The Anki request could not be completed."}})
    else:
        if result is not None:
            send({"id": message.get("id"), "ok": result})
