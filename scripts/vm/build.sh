#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Build the Alpine virtual machine used for the KMS checks (D42).
#   scripts/vm/build.sh
#   KOREINK_VM_SUITE=typing scripts/vm/build.sh   (fcitx5 and squeekboard, docs/15)
#   KOREINK_VM_SUITE=apps scripts/vm/build.sh     (the M4 app trial: KOReader, GTK and Qt apps)
# The disk, kernel and initramfs go to ${XDG_CACHE_HOME:-~/.cache}/koreink-vm. The first run
# downloads about 220 MiB of Alpine packages into a container image, koreink-vm:root.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out="${XDG_CACHE_HOME:-$HOME/.cache}/koreink-vm"
mkdir -p "$out"
packages="alpine-base linux-virt mkinitfs seatd libseat libinput eudev foot gtk4.0-demo font-dejavu mesa-dri-gallium"
if ! podman image exists koreink-vm:root; then
    podman rm -f koreink-vm-build >/dev/null 2>&1 || true
    podman run --platform linux/amd64 --name koreink-vm-build docker.io/library/alpine:3.24 \
        apk add -q $packages
    podman commit -q koreink-vm-build koreink-vm:root
    podman rm koreink-vm-build >/dev/null
fi
suite=${KOREINK_VM_SUITE:-kms}
image=koreink-vm:root
test=guest-test.sh
if [ "$suite" = typing ] || [ "$suite" = apps ]; then
    # About 240 MiB more of Alpine packages, approved by the owner (M3).
    if ! podman image exists koreink-vm:typing; then
        podman rm -f koreink-vm-typing >/dev/null 2>&1 || true
        podman run --platform linux/amd64 --name koreink-vm-typing koreink-vm:root \
            apk add -q fcitx5 fcitx5-gtk4 fcitx5-chinese-addons fcitx5-anthy squeekboard
        podman commit -q koreink-vm-typing koreink-vm:typing
        podman rm koreink-vm-typing >/dev/null
    fi
    image=koreink-vm:typing
    test=guest-typing.sh
fi
size=2560M
if [ "$suite" = apps ]; then
    # About 167 MiB more of Alpine packages, approved by the owner (M4).
    if ! podman image exists koreink-vm:apps; then
        podman rm -f koreink-vm-apps >/dev/null 2>&1 || true
        podman run --platform linux/amd64 --name koreink-vm-apps koreink-vm:typing \
            apk add -q koreader papers gnome-text-editor mousepad kate
        podman commit -q koreink-vm-apps koreink-vm:apps
        podman rm koreink-vm-apps >/dev/null
    fi
    image=koreink-vm:apps
    test=guest-apps.sh
    size=4096M
fi
# Kore Ink itself, built for musl in the Alpine CI container.
"$root/scripts/ci.sh" alpine cargo build -q -p koreink -p koreink-adapter-none
bin="$root/target-alpine/debug"
podman rm -f koreink-vm-export >/dev/null 2>&1 || true
podman create -q --name koreink-vm-export "$image" >/dev/null
podman export -o "$out/root.tar" koreink-vm-export
podman rm koreink-vm-export >/dev/null
# Unpack and pack inside the user namespace, so files keep root as their owner.
podman unshare sh -eu -c '
    out=$1 bin=$2 src=$3 test=$4 size=$5
    rm -rf "$out/root" "$out/disk.img"
    mkdir "$out/root"
    tar -xpf "$out/root.tar" -C "$out/root"
    r=$out/root
    install -m 0755 "$bin/koreink" "$bin/koreinkctl" "$bin/koreink-adapter-none" "$r/usr/bin/"
    mkdir -p "$r/usr/share/koreink/panels"
    cp "$src"/panels/*.ini "$r/usr/share/koreink/panels/"
    mkdir -p "$r/usr/share/koreink/buttons"
    cp "$src"/buttons/*.toml "$r/usr/share/koreink/buttons/"
    install -m 0755 "$src/scripts/vm/$test" "$r/usr/bin/koreink-vm-test"
    mkdir -p "$r/root"
    python3 -I "$src/scripts/vm/sample.py" "$r/root"
    printf "/dev/vda / ext4 rw,relatime 0 1\n" > "$r/etc/fstab"
    echo koreink-vm > "$r/etc/hostname"
    for s in sysinit:devfs sysinit:dmesg sysinit:udev sysinit:udev-trigger sysinit:udev-settle \
             boot:root boot:modules boot:hostname boot:bootmisc boot:sysctl \
             default:seatd default:local shutdown:killprocs shutdown:mount-ro; do
        mkdir -p "$r/etc/runlevels/${s%%:*}"
        ln -sf "/etc/init.d/${s#*:}" "$r/etc/runlevels/${s%%:*}/${s#*:}"
    done
    if [ -e "$r/etc/init.d/dbus" ]; then
        ln -sf /etc/init.d/dbus "$r/etc/runlevels/default/dbus"
    fi
    printf "#!/bin/sh\n/usr/bin/koreink-vm-test\n" > "$r/etc/local.d/koreink.start"
    chmod 0755 "$r/etc/local.d/koreink.start"
    cp "$r/boot/vmlinuz-virt" "$r/boot/initramfs-virt" "$out/"
    mkfs.ext4 -q -L koreink -d "$r" "$out/disk.img" "$size"
    rm -rf "$r" "$out/root.tar"
' sh "$out" "$bin" "$root" "$test" "$size"
echo "$out/disk.img" # text-check: not for people
