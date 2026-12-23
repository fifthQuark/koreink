#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Typing checks inside the KMS test machine (docs/15, M3): fcitx5 with its candidate window,
# squeekboard, and both together. Built with KOREINK_VM_SUITE=typing scripts/vm/build.sh.
# KOREINK-KEY KEYS and KOREINK-CLICK X Y ask scripts/vm/run.py to press keys or click on the host.
export XDG_RUNTIME_DIR=/run/user/0 HOME=/root LIBSEAT_BACKEND=seatd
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
# Start koreink in its own D-Bus session with a command; remember its pid.
start() {
    name=$1
    shift
    dbus-run-session -- koreink --backend kms --panel mono16 -- sh -c "$*" > "$out/$name.log" 2>&1 &
    pid=$!
    sleep 15
}
stop() {
    pkill -TERM -x koreink
    wait "$pid"
    echo "exit $?" >> "$out/$name.log"
    pkill fcitx5
    pkill squeekboard
    sleep 2
    { ps -o pid,args; rc-service seatd status; } > "$out/$name-after.txt" 2>&1
}
visible='gdbus call --session --dest sm.puri.OSK0 --object-path /sm/puri/OSK0 --method sm.puri.OSK0.SetVisible true'
say "KOREINK-BOOTED"

# fcitx5: pinyin, switched on with Ctrl+Space, in foot (which speaks text-input-v3).
mkdir -p /root/.config/fcitx5
cat > /root/.config/fcitx5/profile <<'P'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=pinyin

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=pinyin
Layout=

[GroupOrder]
0=Default
P
start fcitx5 "fcitx5 -d --replace > $out/fcitx5-im.log 2>&1; sleep 5; exec foot"
say "KOREINK-KEY ctrl-spc"
sleep 2
say "KOREINK-KEY n i h a o"
sleep 4
shot fcitx5-candidates
say "KOREINK-KEY spc"
sleep 3
shot fcitx5-committed
stop

# squeekboard alone, its own look.
start squeekboard "squeekboard > $out/squeekboard-osk.log 2>&1 & sleep 5; $visible >> $out/squeekboard-osk.log 2>&1; exec foot"
shot squeekboard-shown
# k o r e, at the places the 1072x1448 run showed.
for xy in 857,1057 910,903 375,903 267,903; do
    say "KOREINK-CLICK ${xy%,*} ${xy#*,}"
    sleep 2
done
shot squeekboard-typed
stop

# squeekboard restyled by the person's GTK 3 style sheet: black keys on white with borders.
mkdir -p /root/.config/gtk-3.0
cat > /root/.config/gtk-3.0/gtk.css <<'C'
sq_view { background: white; }
sq_view sq_button { background: white; color: black; border: 2px solid black; }
C
start squeekboard-styled "squeekboard > $out/squeekboard-styled-osk.log 2>&1 & sleep 5; $visible; exec foot"
shot squeekboard-styled
stop
rm /root/.config/gtk-3.0/gtk.css

# Both at once: fcitx5 first, then squeekboard.
start both "fcitx5 -d --replace > $out/both-fcitx5.log 2>&1; sleep 5; squeekboard > $out/both-osk.log 2>&1 & sleep 5; $visible >> $out/both-osk.log 2>&1; exec foot"
shot both
say "KOREINK-KEY ctrl-spc"
sleep 2
# n i h a o tapped on squeekboard, with fcitx5 holding the input method.
for xy in 750,1213 803,903 643,1057 107,1057 910,903; do
    say "KOREINK-CLICK ${xy%,*} ${xy#*,}"
    sleep 2
done
sleep 2
shot both-candidates
stop

apk info -v 2>/dev/null | grep -E "^(fcitx5|squeekboard|foot)-[0-9]" > "$out/versions.txt"
dmesg > "$out/dmesg.txt"
say "KOREINK-DONE"
poweroff
