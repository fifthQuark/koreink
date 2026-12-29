#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds koreink.org from built packages (D90). It is a file host, with no pages of its own (the
# owner, 2026-12-28): the install script and other files of the koreink-website repository, the
# Alpine and Debian repositories, an update file for each, the signed list of updates that
# Settings > About reads, and a plain list of every file as index.html. Runs as root in
# debian:forky:
#
#   scripts/release/site.sh SITEDIR APKDIR DEBDIR WEBSITEDIR
#
# APKDIR holds scripts/release/apk.sh's output (ARCH/ folders with signed APKINDEX files), DEBDIR
# the .deb files from scripts/release/deb.sh. Either may be "-" to leave that distribution out.
# WEBSITEDIR is a checkout of koreink-website: everything in it but .git, .github and README.md
# goes to the site, and in its install.sh the @NAME@ words below are filled in.
#
# Keys, as the release workflow's secrets give them:
#   ALPINE_KEY, ALPINE_KEY_NAME  the RSA key that signed the Alpine packages; it also signs the
#                                update files and their list (data/update-keys/README.md)
#   DEB_GPG_KEY                  an armoured GPG private key for the apt repository
#   DEB_GPG_PASSPHRASE           its passphrase, if it has one
# CHANNEL is normal (the default) or testing (D97). A testing site is served under testing/ on
# koreink.org (scripts/release/pages.sh puts it there), so its address, and the repositories its
# install.sh adds, end in /testing, and its list of files says what testing versions are.
# SITE_URL (default https://koreink.org, or https://koreink.org/testing for testing), NORMAL_URL
# (the normal channel's address, which a testing install.sh also adds: SITE_URL without /testing),
# ALPINE_RELEASE (v3.24) and DEB_SUITE (forky) can be changed for a test copy of the site. POSIX sh.
set -eu
usage="usage: scripts/release/site.sh SITEDIR APKDIR|- DEBDIR|- WEBSITEDIR" # text-check: not for people (developer script)
site=${1:?$usage}
apkdir=${2:?$usage}
debdir=${3:?$usage}
website=${4:?$usage}
[ -f "$website/install.sh" ] || { echo "$website: not a koreink-website checkout" >&2; exit 2; } # text-check: not for people (developer script)
website=$(cd "$website" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
channel=${CHANNEL:-normal}
case $channel in
    normal) url=${SITE_URL:-https://koreink.org} ;;
    testing) url=${SITE_URL:-https://koreink.org/testing} ;;
    *) echo "CHANNEL is normal or testing, not $channel" >&2; exit 2 ;; # text-check: not for people (developer script)
esac
url=${url%/}
# The normal channel's address, which a testing install.sh adds besides its own (D97).
normal_url=${NORMAL_URL:-${url%/testing}}
alpine_release=${ALPINE_RELEASE:-v3.24}
suite=${DEB_SUITE:-forky}

export DEBIAN_FRONTEND=noninteractive
apt-get update >/dev/null
apt-get install -y --no-install-recommends apt-utils gnupg openssl zip unzip ca-certificates >/dev/null

secret=$(mktemp -d)
chmod 700 "$secret"
trap 'rm -rf "$secret"' EXIT
name=${ALPINE_KEY_NAME:?ALPINE_KEY_NAME names the update key, such as koreink-61a2b3c4.rsa}
# As in apk.sh: abuild names a key NAME.rsa and its public half NAME.rsa.pub, and apk trusts a
# package only when /etc/apk/keys has a file of the very name it was signed with. A name without
# .rsa gets it, so the same key always gives the same name (D97: 0.1.0-r12 and r13 were signed as NAME.pub and
# NAME.rsa.pub, and devices that trusted one refused the other).
case $name in *.rsa) ;; *) name=$name.rsa ;; esac
key=$secret/$name
(umask 077 && printf '%s\n' "${ALPINE_KEY:?ALPINE_KEY holds the update key}" > "$key")
pub=$secret/$name.pub
openssl rsa -in "$key" -pubout -out "$pub" 2>/dev/null
# The same key committed under another name in data/update-keys means the packages would be signed
# with a name devices do not have.
for k in "$root"/data/update-keys/*.pub; do
    [ -f "$k" ] || continue
    if cmp -s "$k" "$pub" && [ "${k##*/}" != "$name.pub" ]; then
        echo "ALPINE_KEY_NAME gives $name.pub, but this key is ${k##*/} in data/update-keys" >&2 # text-check: not for people (developer script)
        exit 2
    fi
done

rm -rf "$site"
mkdir -p "$site"
site=$(cd "$site" && pwd)
# The website's own files first; what follows is added beside them.
tar -C "$website" --exclude=./.git --exclude=./.github --exclude=./README.md -cf - . | tar -C "$site" -xf -
mkdir -p "$site/updates"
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

# The install script, with the site's address and the keys' checksums written in.
sed -i -e "s|@SITE_URL@|$url|g" \
    -e "s|@NORMAL_URL@|$normal_url|g" \
    -e "s|@ALPINE_RELEASE@|$alpine_release|g" \
    -e "s|@APK_KEY_NAME@|$name.pub|g" \
    -e "s|@APK_KEY_SHA256@|$apk_key_sha|g" \
    -e "s|@DEB_SUITE@|$suite|g" \
    -e "s|@DEB_KEY_SHA256@|$deb_key_sha|g" \
    "$site/install.sh"
# A plain list of every file, since GitHub Pages lists no folders.
{
    echo '<!doctype html>'
    if [ "$channel" = testing ]; then
        echo '<html lang="en"><head><meta charset="utf-8"><title>koreink.org testing</title></head><body>'
        echo '<h1>koreink.org testing</h1>'
        echo '<p>Testing versions of Kore Ink, before they are ready. They can have mistakes that lose settings or keep a device from starting until it is repaired with a computer. Devices get them with Settings &gt; Update Kore Ink &gt; Update Channel &gt; Testing.</p>'
        echo "<p>Install with: <code>curl -fsSL $url/install.sh | sh</code></p>"
    else
        echo '<html lang="en"><head><meta charset="utf-8"><title>koreink.org</title></head><body>'
        echo '<h1>koreink.org</h1>'
        echo "<p>Files for Kore Ink. Install with: <code>curl -fsSL $url/install.sh | sh</code></p>"
    fi
    echo '<ul>'
    (cd "$site" && find . -type f ! -name index.html ! -name CNAME ! -name .nojekyll | sed 's|^\./||' | sort) |
        while read -r f; do echo "<li><a href=\"$f\">$f</a></li>"; done
    echo '</ul></body></html>'
} > "$site/index.html"
# GitHub Pages: the custom domain, and no Jekyll. A testing site has them too; pages.sh keeps
# only the top ones.
host=${url#*://}
host=${host%%/*}
echo "$host" > "$site/CNAME"
touch "$site/.nojekyll"
echo "$site"
