#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Open every sample page, and the bar with quick settings, under headless Kore Ink and fail if any
# control has no name for people (docs/10: "An automatic test opens every page and fails if any
# control has no name").
# Then check that the check itself fails on a page with an unnamed button.
#   scripts/check-labels.sh [BINDIR]      default: ${CARGO_TARGET_DIR:-target}/debug
set -eu
bin=${1:-${CARGO_TARGET_DIR:-target}/debug}
run=$(mktemp -d)
trap 'rm -rf "$run"' EXIT
export XDG_RUNTIME_DIR="$run" GSK_RENDERER=cairo
chmod 0700 "$run"
check() {
    which=
    [ "$1" = shell ] || which="--sample $1"
    # Emptied here, not by the redirection below: that runs in the background job, maybe after the
    # first look below, which would then still see the last page's result.
    : > "$run/log"
    # shellcheck disable=SC2086 # $which is two words or none
    "$bin/koreink" --backend headless --size 600x800 --socket "koreink-labels" \
        -- "$bin/koreink-shell" $which --check-labels >> "$run/log" 2>&1 &
    k=$!
    i=0
    # The shell quits by itself after the check; Kore Ink keeps running until stopped.
    while [ $i -lt 60 ] && ! grep -q -i -e "no name" -e "labels checked" "$run/log"; do
        sleep 0.5
        i=$((i + 1))
    done
    kill "$k" 2>/dev/null || true
    wait "$k" 2>/dev/null || true
    if ! grep -q -i "labels checked" "$run/log"; then
        cat "$run/log" >&2
        return 2
    fi
    ! grep -q "no name" "$run/log"
}
bad=0
for page in shell list panel grid detail choice message; do
    if ! check "$page"; then
        echo "page $page: a control has no name, or the check did not run" >&2 # text-check: not for people
        grep "no name" "$run/log" >&2 || true
        bad=1
    fi
done
if KOREINK_SAMPLE_UNNAMED=1 check list; then
    echo "the label check missed an unnamed button" >&2 # text-check: not for people
    bad=1
fi
[ "$bad" = 0 ]
