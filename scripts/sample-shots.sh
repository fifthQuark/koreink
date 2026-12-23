#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Shots of the shell's sample page (docs/05, M4), each page in each sample language, light and
# dark, at 600x800 like the design pictures. Also runs the label check on every page.
#   scripts/sample-shots.sh OUTDIR [page...]
# Runs in the Debian check container, which has Kore Ink's font and a Japanese font.
set -eu
out=${1:?usage: scripts/sample-shots.sh OUTDIR [page...]}
shift
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
case $out in "$root"/*) ;; *) echo "OUTDIR must be inside the repository" >&2; exit 2 ;; esac # text-check: not for people (developer script)
rel=${out#"$root"/}
pages=${*:-list panel grid detail choice message}
exec "$root/scripts/ci.sh" debian sh -eu -c '
    rel=$1 pages=$2
    cargo build -q -p koreink --no-default-features --bin koreink --bin koreinkctl
    cargo build -q -p koreink-shell
    bin=target-debian/debug
    export XDG_RUNTIME_DIR=/tmp/rt KOREINK_LOCALE_DIR=/src/locales GSK_RENDERER=cairo
    mkdir -p -m 0700 "$XDG_RUNTIME_DIR"
    status=0
    for lang in en en_XA ar_XB ja; do
        for mode in light dark; do
            flag=; [ $mode = dark ] && flag=--dark
            for page in $pages; do
                name=$page-$lang-$mode
                $bin/koreink --backend headless --panel mono16 --size 600x800 -- env LANG=$lang.UTF-8 LANGUAGE=$lang \
                    $bin/koreink-shell --sample $page --px-per-mm 4.9 --font "Atkinson Hyperlegible" $flag \
                    > "/src/$rel/$name.log" 2>&1 &
                k=$!
                sleep 3
                $bin/koreinkctl shot "/src/$rel/$name.png" --source
                kill $k; wait $k 2>/dev/null || true
            done
        done
    done
    for page in $pages; do
        $bin/koreink --backend headless --size 600x800 -- $bin/koreink-shell --sample $page --check-labels \
            > "/src/$rel/labels-$page.log" 2>&1 &
        k=$!
        sleep 3
        if grep -q "no name" "/src/$rel/labels-$page.log"; then status=1; cat "/src/$rel/labels-$page.log"; fi
        kill $k 2>/dev/null; wait $k 2>/dev/null || true
    done
    exit $status
' sh "$rel" "$pages"
