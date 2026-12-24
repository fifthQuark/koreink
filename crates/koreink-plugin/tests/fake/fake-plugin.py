#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""A plugin for the runner's tests: answers each method in a way a test checks."""
import json
import os
import sys


def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()


for line in sys.stdin:
    msg = json.loads(line)
    i, method = msg["id"], msg["method"]
    if method == "hello":
        print("hello from stderr", file=sys.stderr, flush=True)
        send({"id": i, "ok": {"name": "Fake", "version": "1.0", "dir": msg["dir"]}})
    elif method == "list":
        send({"id": i, "progress": {"text": "Looking", "part": 0.5}})
        sys.stdout.write("x" * (4 * 1024 * 1024 + 10) + "\n")  # over the limit: skipped
        send({"id": i + 1000, "ok": {"stale": True}})  # another request's: ignored
        send({"id": i, "ok": {"items": [{"id": "b1", "type": "book", "title": "One"}], "next": None}})
    elif method == "content":
        send({"id": i, "error": {"kind": "offline", "message": "No network"}})
    elif method == "slow":
        pass  # never answers
    elif method == "cancel":
        pass
    elif method == "read":
        try:
            with open(msg["path"]) as f:
                send({"id": i, "ok": {"text": f.read()}})
        except OSError as e:
            send({"id": i, "error": {"kind": "not_found", "message": str(e)}})
    elif method == "write":
        try:
            with open(msg["path"], "w") as f:
                f.write("x")
            send({"id": i, "ok": {}})
        except OSError as e:
            send({"id": i, "error": {"kind": "other", "message": str(e)}})
    elif method == "crash":
        os._exit(3)
