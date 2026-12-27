#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds the koreink.org web site from built packages (D90): the Alpine and Debian repositories,
# an update file for each, the signed list of updates that Settings > About reads, the install
# script and the install page. Runs as root in debian:forky:
#
#   scripts/release/site.sh SITEDIR APKDIR DEBDIR
#
# APKDIR holds scripts/release/apk.sh's output (ARCH/ folders with signed APKINDEX files), DEBDIR
# the .deb files from scripts/release/deb.sh. Either may be "-" to leave that distribution out.
#
# Keys, as the release workflow's secrets give them:
#   ALPINE_KEY, ALPINE_KEY_NAME  the RSA key that signed the Alpine packages; it also signs the
#                                update files and their list (data/update-keys/README.md)
#   DEB_GPG_KEY                  an armoured GPG private key for the apt repository
#   DEB_GPG_PASSPHRASE           its passphrase, if it has one
# SITE_URL (default https://koreink.org), ALPINE_RELEASE (v3.24) and DEB_SUITE (forky) can be
# changed for a test copy of the site. POSIX sh.
set -eu
usage="usage: scripts/release/site.sh SITEDIR APKDIR|- DEBDIR|-" # text-check: not for people (developer script)
site=${1:?$usage}
apkdir=${2:?$usage}
debdir=${3:?$usage}
root=$(cd "$(dirname "$0")/../.." && pwd)
url=${SITE_URL:-https://koreink.org}
url=${url%/}
alpine_release=${ALPINE_RELEASE:-v3.24}
suite=${DEB_SUITE:-forky}

export DEBIAN_FRONTEND=noninteractive
apt-get update >/dev/null
apt-get install -y --no-install-recommends apt-utils gnupg openssl zip unzip ca-certificates >/dev/null

secret=$(mktemp -d)
chmod 700 "$secret"
trap 'rm -rf "$secret"' EXIT
name=${ALPINE_KEY_NAME:?ALPINE_KEY_NAME names the update key, such as koreink-61a2b3c4.rsa}
key=$secret/$name
(umask 077 && printf '%s\n' "${ALPINE_KEY:?ALPINE_KEY holds the update key}" > "$key")
pub=$secret/$name.pub
openssl rsa -in "$key" -pubout -out "$pub" 2>/dev/null

rm -rf "$site"
mkdir -p "$site/updates"
site=$(cd "$site" && pwd)
cp "$pub" "$site/$name.pub"
sha() { sha256sum "$1" | cut -d ' ' -f 1; }

# Two update files from one build's packages: Kore Ink's (koreink, its shell and adapter), and
# Kore Ink Reader's, so that each is its own entry in Settings (D90). Documentation, debug
# symbols and names that match nothing are left out.
updates() {
    main=
    reader=
    for f in "$@"; do
        [ -f "$f" ] || continue
        case ${f##*/} in
            *-doc-* | *-doc_* | *-dbgsym_*) ;;
            koreink-reader[-_]*) reader="$reader $f" ;;
            *) main="$main $f" ;;
        esac
    done
    for set in "$main" "$reader"; do
        [ -n "$set" ] || continue
        # shellcheck disable=SC2086 # file names are plain words
        (cd "$site/updates" && sh "$root/scripts/make-update.sh" --zip "$key" $set)
    done
}

# Alpine: the folders apk.sh made, as they are, and an update file for each processor.
apk_key_sha=$(sha "$pub")
if [ "$apkdir" != - ]; then
    for d in "$apkdir"/*/; do
        [ -f "$d/APKINDEX.tar.gz" ] || continue
        arch=$(basename "$d")
        mkdir -p "$site/alpine/$alpine_release/$arch"
        cp "$d"/*.apk "$d/APKINDEX.tar.gz" "$site/alpine/$alpine_release/$arch/"
        # Kore Ink and Kore Ink Reader each get their own update file (D90).
        updates "$d"/koreink*.apk
    done
fi

# Debian: a pool, a Packages list for each processor, and a Release file signed with GPG.
deb_key_sha=
if [ "$debdir" != - ]; then
    export GNUPGHOME="$secret/gnupg"
    mkdir -m 700 "$GNUPGHOME"
    printf '%s\n' "${DEB_GPG_KEY:?DEB_GPG_KEY holds the apt repository key}" |
        gpg --batch --quiet --import
    fpr=$(gpg --batch --with-colons --list-secret-keys | awk -F: '/^fpr:/ { print $10; exit }')
    gpg --batch --export "$fpr" > "$site/koreink.gpg"
    deb_key_sha=$(sha "$site/koreink.gpg")
    sign() {
        printf '%s' "${DEB_GPG_PASSPHRASE:-}" |
            gpg --batch --yes --pinentry-mode loopback --passphrase-fd 0 --local-user "$fpr" "$@"
    }
    repo=$site/debian
    mkdir -p "$repo/pool/main"
    # Debug symbols stay out of the site.
    for f in "$debdir"/*.deb; do
        case $f in *-dbgsym_*) ;; *) cp "$f" "$repo/pool/main/" ;; esac
    done
    arches=$(for f in "$repo"/pool/main/*.deb; do dpkg-deb -f "$f" Architecture; done |
        grep -vx all | sort -u)
    for arch in $arches; do
        list=dists/$suite/main/binary-$arch
        mkdir -p "$repo/$list"
        (cd "$repo" && apt-ftparchive --arch "$arch" packages pool/main > "$list/Packages")
        gzip -9nk "$repo/$list/Packages"
        updates "$repo"/pool/main/koreink*_"$arch".deb "$repo"/pool/main/koreink*_all.deb
    done
    (cd "$repo/dists/$suite" && apt-ftparchive \
        -o APT::FTPArchive::Release::Origin="Kore Ink" \
        -o APT::FTPArchive::Release::Label="Kore Ink" \
        -o APT::FTPArchive::Release::Suite="$suite" \
        -o APT::FTPArchive::Release::Codename="$suite" \
        -o APT::FTPArchive::Release::Components=main \
        -o APT::FTPArchive::Release::Architectures="$(printf '%s\n' "$arches" | tr '\n' ' ' | sed 's/ $//')" \
        release . > Release)
    sign --clearsign -o "$repo/dists/$suite/InRelease" "$repo/dists/$suite/Release"
    sign --armor --detach-sign -o "$repo/dists/$suite/Release.gpg" "$repo/dists/$suite/Release"
fi

# The list of updates (koreink_update::Release), signed like an update's own list.
index=$site/updates/index.toml
echo "format = 1" > "$index"
for z in "$site"/updates/*.zip; do
    [ -f "$z" ] || continue
    m=$(unzip -p "$z" update.toml)
    field() { printf '%s\n' "$m" | sed -n "s/^$1 = \"\\(.*\\)\"\$/\\1/p" | head -n 1; }
    # The package it is compared with: koreink, or the first package of an update without it.
    entry=$(printf '%s\n' "$m" | sed -n 's/^name = "\(.*\)"$/\1/p' | grep -x koreink ||
        printf '%s\n' "$m" | sed -n 's/^name = "\(.*\)"$/\1/p' | head -n 1)
    {
        echo
        echo "[[update]]"
        echo "name = \"$entry\""
        echo "version = \"$(field version)\""
        echo "packages = \"$(field packages)\""
        echo "arch = \"$(field arch)\""
        echo "file = \"$(basename "$z")\""
        echo "size = $(wc -c < "$z" | tr -d ' ')"
        echo "sha256 = \"$(sha "$z")\""
    } >> "$index"
done
openssl dgst -sha256 -sign "$key" -out "$index.sig" "$index"

# The install script and page, with the keys' checksums written in.
for f in install.sh index.html; do
    sed -e "s|@SITE_URL@|$url|g" \
        -e "s|@ALPINE_RELEASE@|$alpine_release|g" \
        -e "s|@APK_KEY_NAME@|$name.pub|g" \
        -e "s|@APK_KEY_SHA256@|$apk_key_sha|g" \
        -e "s|@DEB_SUITE@|$suite|g" \
        -e "s|@DEB_KEY_SHA256@|$deb_key_sha|g" \
        "$root/site/$f" > "$site/$f"
done
cp "$root/site/style.css" "$site/"
# GitHub Pages: the custom domain, and no Jekyll.
host=${url#*://}
host=${host%%/*}
echo "$host" > "$site/CNAME"
touch "$site/.nojekyll"
echo "$site"
