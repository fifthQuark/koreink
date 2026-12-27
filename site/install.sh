#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs Kore Ink from @SITE_URL@ on Alpine, Nura (postmarketOS) or Debian (D90):
#
#   curl -fsSL @SITE_URL@/install.sh | sh
#
# It adds the site's package repository, trusting its key only when the key's SHA-256 matches the
# one written below, and installs Kore Ink, its shell and Kore Ink Reader. The refresh adapter for
# devices that run epdd is added when epdd is installed, or with --epdd. Runs as root, or through
# doas or sudo. POSIX sh, so it runs on BusyBox. Options:
#   --epdd      also install koreink-adapter-epdd
#   --no-reader leave out Kore Ink Reader
#   --repo-only add the repository and its key, install nothing
set -eu

SITE=@SITE_URL@
ALPINE_RELEASE=@ALPINE_RELEASE@
# The RSA key that signs the Alpine packages and the updates Settings installs (D90).
APK_KEY=@APK_KEY_NAME@
APK_KEY_SHA256=@APK_KEY_SHA256@
DEB_SUITE=@DEB_SUITE@
DEB_KEY_SHA256=@DEB_KEY_SHA256@

# Everything is in one function, read whole before it runs, so a download cut short runs nothing.
main() {
    epdd=
    reader=1
    install=1
    for a in "$@"; do
        case $a in
            --epdd) epdd=1 ;;
            --no-reader) reader= ;;
            --repo-only) install= ;;
            *)
                echo "Unknown option: $a" >&2
                exit 2
                ;;
        esac
    done

    say() { printf '%s\n' "$*" >&2; }
    fail() {
        say "Kore Ink was not installed: $*"
        exit 1
    }

    # Root, or the first of doas and sudo.
    if [ "$(id -u)" = 0 ]; then
        as_root=
    elif command -v doas >/dev/null 2>&1; then
        as_root=doas
    elif command -v sudo >/dev/null 2>&1; then
        as_root=sudo
    else
        fail "run this as root, or install doas or sudo."
    fi
    root() { $as_root "$@"; }

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT

    fetch() {
        if command -v curl >/dev/null 2>&1; then
            curl -fsSL -o "$2" "$1"
        elif command -v wget >/dev/null 2>&1; then
            wget -q -O "$2" "$1"
        else
            fail "it needs curl or wget to download."
        fi
    }

    # Download a key and check it against the checksum written in this script.
    key() {
        [ -n "$3" ] || fail "$SITE has no repository for this system."
        fetch "$SITE/$1" "$tmp/$1" || fail "could not download $SITE/$1."
        got=$(sha256sum "$tmp/$1" | cut -d ' ' -f 1)
        [ "$got" = "$3" ] || fail "the key at $SITE/$1 is not the expected one (SHA-256 $got, expected $3)."
        root install -D -m 644 "$tmp/$1" "$2"
        say "Trusted $1 (SHA-256 $3)."
    }

    [ -r /etc/os-release ] || fail "this system does not say what it is (/etc/os-release)."
    # shellcheck disable=SC1091 # the system's own file
    id=$(. /etc/os-release && echo "${ID:-} ${ID_LIKE:-}")

    case " $id " in
        *" alpine "* | *" postmarketos "*)
            [ -n "$epdd" ] || ! command -v epdd >/dev/null 2>&1 || epdd=1
            have=$(cut -d . -f 1,2 /etc/alpine-release 2>/dev/null || true)
            if [ "v$have" != "$ALPINE_RELEASE" ]; then
                say "Note: these packages are built for Alpine $ALPINE_RELEASE, and this is $have."
            fi
            key "$APK_KEY" "/etc/apk/keys/$APK_KEY" "$APK_KEY_SHA256"
            repo=$SITE/alpine/$ALPINE_RELEASE
            if ! grep -qxF "$repo" /etc/apk/repositories; then
                printf '%s\n' "$repo" | root tee -a /etc/apk/repositories >/dev/null
                say "Added $repo to /etc/apk/repositories."
            fi
            root apk update >/dev/null || fail "apk could not read the repositories."
            [ -n "$install" ] || exit 0
            set -- koreink koreink-shell
            [ -z "$reader" ] || set -- "$@" koreink-reader
            [ -z "$epdd" ] || set -- "$@" koreink-adapter-epdd
            # Only what the repository has, so a release without the reader still installs.
            wanted=
            for p in "$@"; do
                if apk search -qe "$p" | grep -qx "$p"; then
                    wanted="$wanted $p"
                else
                    say "Note: $p is not in the repository, so it is left out."
                fi
            done
            # shellcheck disable=SC2086 # package names are plain words
            root apk add $wanted
            ;;
        *" debian "*)
            [ -n "$epdd" ] || ! command -v epdd >/dev/null 2>&1 || epdd=1
            key koreink.gpg /usr/share/keyrings/koreink.gpg "$DEB_KEY_SHA256"
            # Settings > About checks the site's updates with the RSA key (on Alpine, apk's keys).
            key "$APK_KEY" "/etc/koreink/update-keys/$APK_KEY" "$APK_KEY_SHA256"
            printf '%s\n' \
                "Types: deb" \
                "URIs: $SITE/debian" \
                "Suites: $DEB_SUITE" \
                "Components: main" \
                "Signed-By: /usr/share/keyrings/koreink.gpg" > "$tmp/koreink.sources"
            root install -D -m 644 "$tmp/koreink.sources" /etc/apt/sources.list.d/koreink.sources
            say "Added $SITE/debian ($DEB_SUITE) to /etc/apt/sources.list.d/koreink.sources."
            root apt-get update >/dev/null || fail "apt could not read the repositories."
            [ -n "$install" ] || exit 0
            set -- koreink koreink-shell
            [ -z "$reader" ] || set -- "$@" koreink-reader
            [ -z "$epdd" ] || set -- "$@" koreink-adapter-epdd
            wanted=
            for p in "$@"; do
                if apt-cache show "$p" >/dev/null 2>&1; then
                    wanted="$wanted $p"
                else
                    say "Note: $p is not in the repository, so it is left out."
                fi
            done
            # shellcheck disable=SC2086 # package names are plain words
            root env DEBIAN_FRONTEND=noninteractive apt-get install -y $wanted
            ;;
        *)
            fail "this script knows Alpine, Nura and Debian, and this is $id."
            ;;
    esac
    say "Kore Ink is installed. Choose Kore Ink in your login manager, or run koreink-session from a text console."
}

main "$@"
