#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Cut the power during a whole-system update, at each stage, and check that the device still
# works afterwards (D111, docs/04 "System updates").
#
#   scripts/power-cut.sh alpine|debian HELPER [STAGE...]
#
# HELPER is koreink-update built for that distribution. Each run starts a container from an older
# system image (BASE, Alpine 3.24.0 or Debian forky as published), so the distribution's real,
# signed packages have something to update. The helper runs `system install`, and when it reaches
# STAGE the whole container is killed at once, which stops every process as a power cut would.
# The container is started again, the helper's `system resume` runs as the start-time service
# would run it, and then:
#   - the package manager's own checks pass (`dpkg --audit` and `dpkg --verify`, or `apk audit`),
#   - nothing is left to upgrade,
#   - the shell and the package manager still run,
#   - and no journal is left.
# Stages: looking, download-N (N percent downloaded), ready, install-N (N percent installed),
# done. With no STAGE, all of them.
#
# A container keeps what was written before the kill, even if it was not yet on the disk, so
# this cannot show what a real power cut does to files the kernel had not written yet. That needs
# the device itself (docs/05, M5), or a virtual machine whose disk cache is turned off.
set -eu
distro=${1:?usage: scripts/power-cut.sh alpine|debian HELPER [STAGE...]}
helper=${2:?usage: scripts/power-cut.sh alpine|debian HELPER [STAGE...]}
shift 2
engine=${ENGINE:-podman}
image=${IMAGE:-koreink-uptest:$distro}
[ $# -gt 0 ] || set -- looking download-30 ready install-5 install-50 install-90 done
H=/usr/libexec/koreink/koreink-update
helper=$(cd "$(dirname "$helper")" && pwd)/$(basename "$helper")

case $distro in
alpine)
    base='apk audit --system 2>/dev/null >/tmp/base || true'
    health='apk --version >/dev/null &&
        busybox true &&
        test -z "$(apk --no-network --cache-dir /var/cache/koreink/system upgrade --simulate 2>/dev/null | grep -E "Upgrading|Installing")" &&
        bad=$(apk audit --system 2>/dev/null | grep -v " etc/" | grep -vxFf /tmp/base || true) &&
        { [ -z "$bad" ] || { echo "$bad"; false; }; }'
    ;;
debian)
    base='dpkg --verify >/tmp/base 2>&1 || true'
    health='apt-get --version >/dev/null &&
        bash -c true &&
        test -z "$(dpkg --audit)" &&
        apt-get -qq check &&
        test "$(apt-get -s upgrade --with-new-pkgs | grep -c ^Inst)" = 0 &&
        bad=$(dpkg --verify 2>&1 | grep -v " c /" | grep -vxFf /tmp/base || true) &&
        { [ -z "$bad" ] || { echo "$bad"; false; }; }'
    ;;
*)
    echo "unknown distribution: $distro" >&2 # text-check: not for people
    exit 2
    ;;
esac

# Watches the helper's output from inside the container and kills every process at once when
# it reaches the stage. Only shell built-ins, because the programs on disk are what the update
# is replacing: a sed or awk started halfway through a C library update may not run.
watch='
    stage=$1
    case $stage in
    download-*) want=${stage#*-} st=downloading ;;
    install-*) want=${stage#*-} st=installing ;;
    *) want= st= ;;
    esac
    n=0
    while :; do
        hit= inside= ended=
        while IFS= read -r l; do
            case $l in
            "stage $stage") hit=1 ;;
            "stage $st") inside=1 ;;
            "stage "*) inside= ;;
            "progress "*) [ -n "$inside" ] && [ "${l#progress }" -ge "${want:-101}" ] && hit=1 ;;
            "done "*) [ "$stage" = done ] && hit=1; ended=1 ;;
            "failed "*) ended=1 ;;
            esac
        done </tmp/out
        if [ -n "$hit" ]; then kill -9 -1; exit 0; fi
        if [ -n "$ended" ]; then echo "the helper ended first:"; cat /tmp/out; exit 1; fi
        n=$((n + 1))
        [ $n -lt 1000000 ] || { echo "never reached"; exit 1; }
    done'

failed=0
for stage in "$@"; do
    name="koreink-cut-$distro-$stage"
    $engine rm -f "$name" >/dev/null 2>&1 || true
    $engine run -d --name "$name" --network host \
        -e https_proxy="${https_proxy:-${HTTPS_PROXY:-}}" \
        -v "$helper:$H:ro" "$image" sleep 100000 >/dev/null
    # What the package manager's check says before the update, such as folders the image left out.
    $engine exec "$name" sh -c "$base"
    # The shell's "go" is waiting in the pipe. For a cut at "ready", nothing is said and the
    # pipe stays open, so the helper waits there.
    feed='echo go'
    [ "$stage" = ready ] && feed='sleep 100000'
    $engine exec -d "$name" sh -c "$feed | $H system install >/tmp/out 2>/tmp/err"
    # Watched from inside, so the cut comes within milliseconds of the stage. Killing every
    # process at once is the power cut; the container is then stopped and started again.
    if ! $engine exec "$name" sh -c "$watch" sh "$stage"; then
        echo "FAIL $distro $stage: the stage was never reached" # text-check: not for people
        failed=1
    fi
    at=$($engine exec "$name" sh -c 'grep -v ^progress /tmp/out | tail -n 1; grep ^progress /tmp/out | tail -n 1' | tr '\n' ' ')
    $engine kill -s KILL "$name" >/dev/null
    $engine start "$name" >/dev/null
    journal=$($engine exec "$name" sh -c "test -f /var/lib/koreink/update/journal.toml && echo yes || echo no")
    resumed=$($engine exec "$name" sh -c "$H system resume 2>/tmp/err-resume | grep -v ^progress | tr '\n' ' '") || true
    # A cut before installing leaves nothing to finish: install again, as the person would.
    again=$($engine exec "$name" sh -c "echo go | $H system install 2>/tmp/err-again | grep -v ^progress | tail -n 1") || true
    if $engine exec "$name" sh -c "$health" >/tmp/koreink-cut-health 2>&1 &&
        $engine exec "$name" sh -c "! test -e /var/lib/koreink/update/journal.toml"; then
        echo "ok   $distro $stage: cut after [$at] journal=$journal; resume: $resumed; then: $again" # text-check: not for people
    else
        echo "FAIL $distro $stage: cut after [$at] journal=$journal; resume: $resumed; then: $again" # text-check: not for people
        sed 's/^/     /' /tmp/koreink-cut-health
        $engine exec "$name" sh -c 'tail -n 20 /tmp/err-resume /tmp/err-again' | sed 's/^/     /'
        failed=1
    fi
    [ -n "${KEEP:-}" ] || $engine rm -f "$name" >/dev/null
done
exit $failed
