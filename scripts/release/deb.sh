#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds Kore Ink's Debian packages for koreink.org (D90). Runs as root in debian:forky, for the
# machine's own processor:
#
#   scripts/release/deb.sh OUTDIR [REPOSITORY...]
#
# REPOSITORY is a checkout to build, this one by default; give Kore Ink Reader's too, with its engine
# submodules checked out. The .deb files go to OUTDIR/. They are not signed one by one: the apt
# repository's Release file is (scripts/release/site.sh). POSIX sh.
set -eu
out=${1:?usage: scripts/release/deb.sh OUTDIR [REPOSITORY...]}
shift
here=$(cd "$(dirname "$0")/../.." && pwd)
[ $# -gt 0 ] || set -- "$here"
mkdir -p "$out"
out=$(cd "$out" && pwd)

export DEBIAN_FRONTEND=noninteractive
apt-get update >/dev/null
apt-get install -y --no-install-recommends build-essential devscripts equivs git ca-certificates >/dev/null

for repo in "$@"; do
    repo=$(cd "$repo" && pwd)
    work=$(mktemp -d)
    # dpkg-buildpackage writes its packages beside the source folder, so build in a copy.
    # Without build folders, which can be large in a working copy.
    mkdir "$work/src"
    tar -C "$repo" --exclude='./target*' -cf - . | tar -C "$work/src" -xf -
    (
        cd "$work/src"
        rm -rf debian
        cp -R packaging/debian debian
        mk-build-deps -i -r -t 'apt-get -y --no-install-recommends' debian/control >/dev/null
        cargo fetch --locked >/dev/null
        dpkg-buildpackage -b -us -uc
    )
    cp "$work"/*.deb "$out/"
    rm -rf "$work"
done
ls "$out"
