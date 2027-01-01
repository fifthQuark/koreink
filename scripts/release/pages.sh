#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Puts a site built by scripts/release/site.sh into a checkout of koreink-website's pages branch,
# which GitHub Pages serves as koreink.org (D90). koreink.org has two update channels (D97): the
# normal one at the top, and the testing one under testing/. Publishing one channel keeps the
# other as it was:
#
#   scripts/release/pages.sh PAGESDIR SITEDIR normal|testing
#
# normal   everything in PAGESDIR but .git and testing/ is replaced by SITEDIR
# testing  PAGESDIR/testing/ is replaced by SITEDIR, without its CNAME and .nojekyll, which stay
#          at the top (and are copied there when the top has none, before any normal release)
#
# The top list of files links to testing/ while there is one. POSIX sh.
set -eu
usage="usage: scripts/release/pages.sh PAGESDIR SITEDIR normal|testing" # text-check: not for people (developer script)
pages=${1:?$usage}
site=${2:?$usage}
channel=${3:?$usage}
[ -d "$pages" ] || { echo "$pages: no such folder" >&2; exit 2; } # text-check: not for people (developer script)
[ -f "$site/updates/index.toml" ] || { echo "$site: not a built site" >&2; exit 2; } # text-check: not for people (developer script)

case $channel in
    normal)
        find "$pages" -mindepth 1 -maxdepth 1 ! -name .git ! -name testing -exec rm -rf {} +
        tar -C "$site" -cf - . | tar -C "$pages" -xf -
        ;;
    testing)
        rm -rf "$pages/testing"
        mkdir "$pages/testing"
        tar -C "$site" --exclude=./CNAME --exclude=./.nojekyll -cf - . | tar -C "$pages/testing" -xf -
        for f in CNAME .nojekyll; do
            [ -e "$pages/$f" ] || [ ! -e "$site/$f" ] || cp "$site/$f" "$pages/$f"
        done
        ;;
    *)
        echo "$usage" >&2
        exit 2
        ;;
esac

# The top list of files names the testing channel's folder, which it does not list itself.
top=$pages/index.html
if [ -f "$top" ] && [ -d "$pages/testing" ] && ! grep -q 'href="testing/"' "$top"; then
    awk '/^<ul>$/ && !done { print "<p>Testing versions, which can have mistakes: <a href=\"testing/\">testing/</a></p>"; done = 1 } { print }' \
        "$top" > "$top.new"
    mv "$top.new" "$top"
fi
