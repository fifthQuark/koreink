#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds and signs Kore Ink's Alpine packages for koreink.org (D90). Runs as root in alpine:3.24,
# for the machine's own processor:
#
#   scripts/release/apk.sh OUTDIR [REPOSITORY...]
#
# REPOSITORY is a checkout to build, this one by default; give Kore Ink Reader's too, with its engine
# submodules checked out. The packages, and an APKINDEX.tar.gz signed by abuild, go to
# OUTDIR/ARCH/. The key is ALPINE_KEY (the private key, PEM) named ALPINE_KEY_NAME (such as
# koreink-61a2b3c4.rsa). The public key is written to OUTDIR/NAME.pub. POSIX sh.
set -eu
out=${1:?usage: scripts/release/apk.sh OUTDIR [REPOSITORY...]}
shift
here=$(cd "$(dirname "$0")/../.." && pwd)
[ $# -gt 0 ] || set -- "$here"
mkdir -p "$out"
out=$(cd "$out" && pwd)

# abuild installs what each package needs from the index, so read it first.
apk update >/dev/null
apk add abuild build-base git openssl >/dev/null

keys=/root/.abuild
mkdir -p "$keys"
chmod 700 "$keys"
name=${ALPINE_KEY_NAME:?ALPINE_KEY_NAME names the key, such as koreink-61a2b3c4.rsa}
# abuild names a key NAME.rsa and its public half NAME.rsa.pub, and apk trusts a package only when
# /etc/apk/keys has a file of the very name it was signed with. A name without .rsa gets it, so the
# same key always gives the same name (D97: 0.1.0-r12 and r13 were signed as NAME.pub and
# NAME.rsa.pub, and devices that trusted one refused the other).
case $name in *.rsa) ;; *) name=$name.rsa ;; esac
(umask 077 && printf '%s\n' "${ALPINE_KEY:?ALPINE_KEY holds the private key}" > "$keys/$name")
openssl rsa -in "$keys/$name" -pubout -out "$keys/$name.pub" 2>/dev/null
cp "$keys/$name.pub" /etc/apk/keys/
cp "$keys/$name.pub" "$out/"
printf 'PACKAGER_PRIVKEY="%s"\n' "$keys/$name" > "$keys/abuild.conf"

# abuild uses a new, empty CARGO_HOME unless one is given, so give the one fetched into.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
arch=$(apk --print-arch)
dest=$(mktemp -d)
for repo in "$@"; do
    repo=$(cd "$repo" && pwd)
    # Crates are fetched once, then the build runs offline (packaging/README.md).
    (cd "$repo" && cargo fetch --locked >/dev/null)
    (cd "$repo/packaging/alpine" && REPODEST="$dest" abuild -F -r)
done
# abuild puts them in REPODEST/<folder above APKBUILD's>/ARCH, with a signed APKINDEX.
mkdir -p "$out/$arch"
cp "$dest"/*/"$arch"/* "$out/$arch/"
rm -rf "$dest"
rm -f "$keys/$name"
ls "$out/$arch"
