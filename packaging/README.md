# Packages

Kore Ink's packages for Debian and Alpine (docs/09 "Packages"). Both build from this repository with the
distribution's own Rust, offline, from a vendored `CARGO_HOME` (`cargo fetch --locked` once, with network).
`scripts/install.sh` puts everything in place for both, so the two stay the same.

| Package | Holds |
|---|---|
| `koreink` | The compositor, `koreinkctl`, `koreink-session`, the session file for login managers, the default readers list, panel profiles, page button files, the update helper and its polkit files (D82) |
| `koreink-shell` | The shell, the OPDS catalog plugin, themes, keyboard app files, English and Hebrew text |
| `koreink-adapter-epdd` | The refresh adapter for devices that run `epdd`. Only for those devices |

The compositor is built without the nested development window, which needs GL (D42).

## Debian

```sh
ln -s packaging/debian debian
CARGO_HOME=/path/to/vendored/cargo dpkg-buildpackage -b -us -uc
```

## Alpine and Nura

```sh
cd packaging/alpine
CARGO_HOME=/path/to/vendored/cargo abuild -r
```

## Starting a session

A login manager lists **Kore Ink** from `/usr/share/wayland-sessions/koreink.desktop`, which runs
`koreink-session`. From a text console, run `koreink-session` by hand. It starts the compositor on the real
screen, which starts the shell and any installed refresh adapter, and starts each again if it stops,
waiting longer after each crash. When no session bus is running, as on a text console or with greetd on
OpenRC, `koreink-session` starts one with `dbus-run-session`: the on-screen keyboard needs it to show
itself, and the shell to save settings. The Alpine shell package depends on squeekboard, since Alpine has
no Recommends; the Debian one recommends it.

The `Maintainer` line in `debian/control` is a placeholder until the owner chooses one.

## Update files

Settings > About > Update Kore Ink installs an update file (D82). Make one from a build's packages:

```sh
# Alpine and Nura: abuild's key, which abuild-keygen -a -i also put in /etc/apk/keys
scripts/make-update.sh ~/.abuild/*.rsa ~/packages/packaging/aarch64/koreink-*0.1.0-r4.apk
# Debian: any RSA key whose public half is in /etc/koreink/update-keys/ on the device
scripts/make-update.sh update-key.rsa ../koreink*_0.1.0+r4_arm64.deb
```

Each build that is to update a device needs a higher release: `pkgrel` in `alpine/APKBUILD`, and a new
`debian/changelog` entry with the same number. Copy the `.tar` it prints to the device and pick it in
Settings. Leave out a package the device should not have, such as `koreink-adapter-epdd`, or keep it:
only packages already installed are updated.
