#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Installs what Kore Ink ships, for the packages (docs/09 "Packages"):
#
#   scripts/install.sh DESTDIR [PREFIX] [BUILD_DIR]
#
# DESTDIR is the staging folder, PREFIX defaults to /usr, BUILD_DIR to target/release. Programs
# go in PREFIX/bin, data in PREFIX/share/koreink. POSIX sh and BusyBox install only (docs/09).
set -eu

dest=$1
prefix=${2:-/usr}
build=${3:-target/release}
root=$(cd "$(dirname "$0")/.." && pwd)
bin=$dest$prefix/bin
share=$dest$prefix/share

install -d "$bin"
for p in koreink koreinkctl koreink-shell koreink-opds koreink-backup koreink-adapter-epdd; do
    install -m 755 "$build/$p" "$bin/$p"
done
install -m 755 "$root/session/koreink-session" "$bin/koreink-session"
# Run once at each start, to see whether apps gain from the GPU (D109).
install -D -m 755 "$build/koreink-gpu-check" "$dest$prefix/libexec/koreink/koreink-gpu-check"
# Updates from Settings > About (D82): the root helper, started only through polkit.
install -D -m 755 "$build/koreink-update" "$dest$prefix/libexec/koreink/koreink-update"
install -D -m 644 "$root/data/polkit/org.koreink.update.policy" \
    "$share/polkit-1/actions/org.koreink.update.policy"
install -D -m 644 "$root/data/polkit/50-koreink-update.rules" \
    "$share/polkit-1/rules.d/50-koreink-update.rules"
# Restart and turn off with no password for the person at the device (D140).
install -D -m 644 "$root/data/polkit/50-koreink-power.rules" \
    "$share/polkit-1/rules.d/50-koreink-power.rules"
# The public keys that sign updates on Kore Ink's web site (D90), trusted by the update helper.
install -d "$share/koreink/update-keys"
for f in "$root"/data/update-keys/*.pub; do
    [ -e "$f" ] || continue
    install -m 644 "$f" "$share/koreink/update-keys/"
done
# People (docs/18, D131): the PIN checker and the lock's PAM check, their PAM files and the PIN
# policy. koreink-pin is made set-group-id koreink-pin by the package's own install script, once
# that group exists. PAM_FLAVOR says which distribution's PAM files: debian or alpine.
install -D -m 755 "$build/koreink-pin" "$dest$prefix/libexec/koreink/koreink-pin"
install -D -m 755 "$build/koreink-auth" "$dest$prefix/libexec/koreink/koreink-auth"
install -D -m 644 "$root/data/polkit/org.koreink.pin.policy" \
    "$share/polkit-1/actions/org.koreink.pin.policy"
# What opens at start and the one tap at the greeter, and greetd's file for ready-made images,
# which copy it to /etc/greetd (a package never replaces the login manager).
install -D -m 755 "$build/koreink-start" "$dest$prefix/libexec/koreink/koreink-start"
install -D -m 644 "$root/data/polkit/org.koreink.start.policy" \
    "$share/polkit-1/actions/org.koreink.start.policy"
install -D -m 644 "$root/data/greetd/config.toml" "$share/koreink/greetd/config.toml"
install -D -m 644 "$root/data/polkit/50-koreink-setup.rules" "$share/koreink/greetd/50-koreink-setup.rules"
# What the USB port does with a computer (docs/25, D113).
install -D -m 755 "$build/koreink-usb" "$dest$prefix/libexec/koreink/koreink-usb"
install -D -m 755 "$build/koreink-connect" "$dest$prefix/libexec/koreink/koreink-connect"
install -D -m 644 "$root/data/polkit/org.koreink.usb.policy" \
    "$share/polkit-1/actions/org.koreink.usb.policy"
install -d "$share/koreink/devices" "$share/koreink/usb"
# The time zone's Set Automatically asks GeoClue for the city (docs/25, D138).
install -D -m 644 "$root/data/geoclue/koreink.conf" "$dest/etc/geoclue/conf.d/koreink.conf"
flavor=${PAM_FLAVOR:-debian}
for f in koreink-unlock koreink-greeter; do
    install -D -m 644 "$root/data/pam/$f.$flavor" "$dest/etc/pam.d/$f"
done
# Recovery (docs/23, D132): its root helper, its polkit actions, and the one run at each start,
# for the distribution's own service manager.
install -D -m 755 "$build/koreink-recovery" "$dest$prefix/libexec/koreink/koreink-recovery"
install -D -m 644 "$root/data/polkit/org.koreink.recovery.policy" \
    "$share/polkit-1/actions/org.koreink.recovery.policy"
if [ "$flavor" = alpine ]; then
    install -D -m 755 "$root/data/init/koreink-recovery.openrc" "$dest/etc/init.d/koreink-recovery"
    # Nura/postmarketOS's firewall lets phones and computers reach Phones and Computers
    # (docs/22); without it they cannot find the device.
    install -D -m 644 "$root/data/nftables/60_koreink-connect.nft" \
        "$dest/etc/nftables.d/60_koreink-connect.nft"
fi
install -D -m 644 "$root/session/koreink.desktop" "$share/wayland-sessions/koreink.desktop"
install -D -m 644 "$root/session/koreink-mimeapps.list" "$share/applications/koreink-mimeapps.list"
# Kore Ink's portal backend, in the shell, and which portals it answers (docs/26).
install -D -m 644 "$root/data/portal/koreink.portal" "$share/xdg-desktop-portal/portals/koreink.portal"
install -D -m 644 "$root/data/portal/koreink-portals.conf" "$share/xdg-desktop-portal/koreink-portals.conf"

for d in panels buttons themes; do
    install -d "$share/koreink/$d"
    for f in "$root/$d"/*; do
        install -m 644 "$f" "$share/koreink/$d/"
    done
done
install -d "$share/koreink/keyboards"
for f in "$root"/data/keyboards/*.toml; do
    install -m 644 "$f" "$share/koreink/keyboards/"
done
# Only the languages that ship (docs/15).
for l in en he; do
    install -D -m 644 "$root/locales/$l/koreink.ftl" "$share/koreink/locales/$l/koreink.ftl"
done
install -D -m 644 "$root/crates/koreink-opds/plugin.toml" \
    "$share/koreink/plugins/org.koreink.opds/plugin.toml"

install -d "$share/doc/koreink"
for f in README.md THIRD-PARTY.md LICENSE-MIT LICENSE-APACHE; do
    install -m 644 "$root/$f" "$share/doc/koreink/"
done
