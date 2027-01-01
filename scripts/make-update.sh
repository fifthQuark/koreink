#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes a Kore Ink update file from built packages, for Settings > About > Update Kore Ink (D82):
#
#   scripts/make-update.sh [--zip] KEY PACKAGE...
#
# KEY is an RSA private key, such as the one abuild-keygen made in ~/.abuild/. PACKAGEs are the
# .apk or .deb files of one build, all for the same distribution and processor. The update file,
# koreink-update-VERSION-ARCH.tar, is written in the current folder; with --zip it is
# koreink-update-VERSION-ARCH.zip instead, which needs the zip program (D89). An update without
# the koreink package, such as Kore Ink Reader's own (D90), is named after its first package:
# koreink-update-reader-VERSION-ARCH.zip for koreink-reader.
#
# Devices trust the matching public key when it is in /etc/koreink/update-keys/, or, on Alpine
# and Nura, in /etc/apk/keys/ (where abuild-keygen -i puts it). POSIX sh, BusyBox or GNU tools,
# openssl, sha256sum, and dpkg-deb for .deb files.
set -eu

zip=
if [ "${1:-}" = --zip ]; then
    zip=1
    shift
fi
if [ $# -lt 2 ]; then
    echo "usage: scripts/make-update.sh [--zip] KEY PACKAGE..." >&2 # text-check: not for people
    exit 2
fi
key=$1
shift

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

kind=
arch=
version=
first_version=
first_name=
packages=
list=
for f in "$@"; do
    file=${f##*/}
    case "$file" in
        *.apk)
            k=apk
            info=$(tar -xzOf "$f" .PKGINFO 2>/dev/null || true)
            name=$(printf '%s\n' "$info" | sed -n 's/^pkgname = //p')
            ver=$(printf '%s\n' "$info" | sed -n 's/^pkgver = //p')
            a=$(printf '%s\n' "$info" | sed -n 's/^arch = //p')
            ;;
        *.deb)
            k=deb
            name=$(dpkg-deb -f "$f" Package)
            ver=$(dpkg-deb -f "$f" Version)
            a=$(dpkg-deb -f "$f" Architecture)
            ;;
        *)
            echo "$f: not an .apk or .deb file" >&2 # text-check: not for people
            exit 1
            ;;
    esac
    if [ -z "$name" ] || [ -z "$ver" ] || [ -z "$a" ]; then
        echo "$f: cannot read its name, version and processor" >&2 # text-check: not for people
        exit 1
    fi
    case "$name" in
        koreink*) ;;
        *)
            echo "$f: $name is not a Kore Ink package" >&2 # text-check: not for people
            exit 1
            ;;
    esac
    if [ -n "$kind" ] && [ "$kind" != "$k" ]; then
        echo "all packages must be .apk or all .deb" >&2 # text-check: not for people
        exit 1
    fi
    kind=$k
    # Packages for any processor (noarch, all) fit every update.
    case "$a" in
        noarch | all) ;;
        *)
            if [ -n "$arch" ] && [ "$arch" != "$a" ]; then
                echo "packages for two processors: $arch and $a" >&2 # text-check: not for people
                exit 1
            fi
            arch=$a
            ;;
    esac
    [ -n "$first_version" ] || first_version=$ver
    [ -n "$first_name" ] || first_name=$name
    [ "$name" = koreink ] && version=$ver
    cp "$f" "$work/$file"
    sum=$(sha256sum "$work/$file" | cut -d ' ' -f 1)
    list="$list
[[package]]
name = \"$name\"
version = \"$ver\"
file = \"$file\"
sha256 = \"$sum\"
"
    packages="$packages $file"
done
stem=koreink-update
if [ -z "$version" ]; then
    version=$first_version
    [ "$first_name" = koreink ] || stem="koreink-update-${first_name#koreink-}"
fi
if [ -z "$arch" ]; then
    echo "no package names a processor" >&2 # text-check: not for people
    exit 1
fi

{
    echo "format = 1"
    echo "version = \"$version\""
    echo "packages = \"$kind\""
    echo "arch = \"$arch\""
    printf '%s' "$list"
} > "$work/update.toml"
openssl dgst -sha256 -sign "$key" -out "$work/update.toml.sig" "$work/update.toml"

# The file is named with the version as people see it: 2.0.1, not Alpine's 2.0.1-r0 (D139).
named=${version%-r0}
if [ -n "$zip" ]; then
    out="$stem-$named-$arch.zip"
    here=$(pwd)
    rm -f "$out"
    # shellcheck disable=SC2086 # file names are plain words, checked above
    (cd "$work" && zip -q -X "$here/$out" update.toml update.toml.sig $packages)
else
    out="$stem-$named-$arch.tar"
    # shellcheck disable=SC2086 # file names are plain words, checked above
    tar -C "$work" -cf "$out" update.toml update.toml.sig $packages
fi
echo "$out"
