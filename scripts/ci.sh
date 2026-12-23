#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Run a command in the Debian or Alpine build container, the same ones CI uses.
#   scripts/ci.sh debian|alpine [command...]      default command: scripts/check.sh
set -eu
distro=${1:?usage: scripts/ci.sh debian|alpine [command...]}
shift
root=$(cd "$(dirname "$0")/.." && pwd)
image="koreink-ci:$distro"
# Always this machine's own architecture: a base image pulled for an emulated test must not
# turn the normal containers into emulated ones.
arch=$(podman info --format '{{.Host.Arch}}')
if [ "$(podman image inspect --format '{{.Architecture}}' "$image" 2>/dev/null)" != "$arch" ]; then
    podman build --platform "linux/$arch" -t "$image" -f "$root/ci/Containerfile.$distro" "$root/ci"
fi
cache="${XDG_CACHE_HOME:-$HOME/.cache}/koreink-ci/$distro"
mkdir -p "$cache/cargo"
[ $# -gt 0 ] || set -- scripts/check.sh
exec podman run --rm -i --userns=keep-id --security-opt label=disable \
    -v "$root:/src" -w /src \
    -v "$cache/cargo:/cargo" -e CARGO_HOME=/cargo \
    -e CARGO_TARGET_DIR="/src/target-$distro" \
    "$image" "$@"
