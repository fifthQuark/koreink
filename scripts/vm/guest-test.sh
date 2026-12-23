#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Runs inside the KMS test machine at boot (scripts/vm/build.sh), then powers it off.
# Lines starting with KOREINK- on the serial port ask scripts/vm/run.py to act on the host.
export XDG_RUNTIME_DIR=/run/user/0 HOME=/root LIBSEAT_BACKEND=seatd
mkdir -p -m 0700 "$XDG_RUNTIME_DIR"
out=/root/shots
mkdir -p "$out"
say() { echo "$*" > /dev/ttyS0; }
say "KOREINK-BOOTED"
for panel in ${KOREINK_PANELS:-mono16 cfa}; do
    for app in foot gtk4-widget-factory; do
        name=$panel-$app
        koreink --backend kms --panel "$panel" -- "$app" > "$out/$name.log" 2>&1 &
        pid=$!
        sleep 15
        if [ "$app" = foot ]; then
            say "KOREINK-TYPE echo Kore Ink on KMS"
            sleep 8
        fi
        koreinkctl shot "$out/$name.png"
        koreinkctl get-state > "$out/$name.json"
        say "KOREINK-SHOT $name"
        sleep 3
        kill "$pid"
        wait "$pid"
        echo "exit $?" >> "$out/$name.log"
    done
done
dmesg > "$out/dmesg.txt"
say "KOREINK-DONE"
poweroff
