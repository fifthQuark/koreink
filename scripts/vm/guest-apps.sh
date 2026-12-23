#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# M4 app trial inside the KMS test machine: unmodified KOReader, GTK 4, GTK 3 and Qt 6 apps
# under Kore Ink. Built with KOREINK_VM_SUITE=apps scripts/vm/build.sh.
export XDG_RUNTIME_DIR=/run/user/0 HOME=/root LIBSEAT_BACKEND=seatd LANG=en_US.UTF-8
mkdir -p -m 0700 "$XDG_RUNTIME_DIR"
out=/root/shots
mkdir -p "$out"
say() { echo "$*" > /dev/ttyS0; }
shot() {
    koreinkctl shot "$out/$1.png"
    koreinkctl get-state > "$out/$1.json"
    say "KOREINK-SHOT $1"
    sleep 2
}
start() {
    name=$1
    shift
    dbus-run-session -- koreink --backend kms --panel mono16 -- sh -c "$*" > "$out/$name.log" 2>&1 &
    pid=$!
    sleep 30
}
stop() {
    pkill -TERM -x koreink
    wait "$pid"
    echo "exit $?" >> "$out/$name.log"
    sleep 3
    ps -o pid,args > "$out/$name-after.txt" 2>&1
}
# Open, look, turn a page (Page Down), look again, tap the middle, look again.
trial() {
    name=$1
    shift
    start "$name" "$*"
    shot "$name-open"
    say "KOREINK-KEY pgdn"
    sleep 4
    shot "$name-page"
    say "KOREINK-CLICK 536 724"
    sleep 4
    shot "$name-tap"
    stop
}
say "KOREINK-BOOTED"
trial koreader "SDL_VIDEODRIVER=wayland exec koreader /root/sample.pdf > $out/koreader-app.log 2>&1"
trial papers "exec papers /root/sample.pdf > $out/papers-app.log 2>&1"
trial text-editor "exec gnome-text-editor /root/sample.txt > $out/text-editor-app.log 2>&1"
trial mousepad "exec mousepad /root/sample.txt > $out/mousepad-app.log 2>&1"
trial kate "QT_QPA_PLATFORM=wayland exec kate /root/sample.txt > $out/kate-app.log 2>&1"
apk info -v 2>/dev/null | grep -E "^(koreader|papers|gnome-text-editor|mousepad|kate|gtk4.0|gtk\+3.0|qt6-qtbase|sdl3)-[0-9]" > "$out/versions.txt"
dmesg > "$out/dmesg.txt"
say "KOREINK-DONE"
poweroff
