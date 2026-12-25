# 09 Distributions

**Focus:** Debian and Alpine, including Nura (postmarketOS until September 2026), which is built on
Alpine. **Goal:** work elsewhere without special code.

## Versions to support

| | Baseline | Why |
|---|---|---|
| Debian | 14 "forky" (testing now), 13 best effort | 13 has Qt 6.8 and gtk4-layer-shell 1.0; testing has Qt 6.11 and 1.3 |
| Alpine | 3.24 and later | First checked release with Qt 6.11, and Nura 26.06 is based on it |
| CPU | 64-bit ARM and x86_64 first. 32-bit ARM (armv7) kept building | Older e-readers are 32-bit |

Versions read in December 2026. Check them again before M4.

## What differs

| | Debian | Alpine | What Kore Ink does |
|---|---|---|---|
| C library | glibc | musl | Use neither's extras. Set thread stack sizes explicitly, because musl's default is small |
| Service manager | systemd | OpenRC | Depends on neither. The compositor supervises its own helpers |
| Nura | | systemd or OpenRC, depending on the interface | Same |
| Suspend, seat, brightness | logind | elogind | One D-Bus interface, `org.freedesktop.login1` |
| Package service | PackageKit | apk-polkit-rs | Two backends in Get apps |
| Updates from a file (D82) | `apt-get`, `.deb` | `apk`, `.apk` | `koreink-update` uses whichever package tool is there. Its polkit rule names both admin groups, `sudo` and `wheel` |
| Session start | greetd on our images, any login manager otherwise | The same | One Wayland session file, plus running `koreink` by hand |
| Users who may change the device | group `sudo` | group `wheel` | Ask AccountsService whether a user is an administrator. Never name the group in code |
| Shell scripts | dash | BusyBox | POSIX `sh` only, no bash |

**Only three places may know the distribution:** the Get apps backend, `packaging/`, and the list of
suggested packages in Settings. Everywhere else, detect the *feature* (is this D-Bus service there?),
never the distribution's name.

## Keeping it portable

- Use only standard interfaces: D-Bus services, XDG folders, `.desktop` files, `mimeapps.list`.
- Smithay reaches the seat through libseat, which works with logind, elogind and seatd.
- Allow running with **no** login service, for a Kindle chroot: suspend and brightness are then
  hidden, and input devices can be listed in the config file.
- Do not link systemd libraries directly (D42). Log to standard error and let the system collect it.
- Rust on Alpine: link to the system's shared libraries (`-C target-feature=-crt-static`), because
  GTK and libinput are shared libraries.
- `Cargo.lock` is committed and vendoring works offline, since both distributions build that way.

## Packages

- Provide `packaging/debian/` and `packaging/alpine/APKBUILD`. Split into `koreink`, `koreink-shell`,
  and one package per adapter, so devices install only what they need.
- Fonts are separate packages (`docs/15`). The base install has fonts for Latin, Greek, Cyrillic, Hebrew and Arabic.
- `koreink` recommends, but does not require, `koreink-reader`, KOReader and an on-screen keyboard.
- Submitting to Debian or Alpine themselves comes after a first release, and only when the owner
  asks. Check their rules on AI-written code first (`docs/14`).

## Acceptance checks

- [ ] The full test suite passes in Debian and Alpine containers, x86_64 and aarch64
- [ ] A session starts, opens a book and suspends on Debian with systemd and on Alpine with OpenRC
      and elogind
- [ ] Killing the shell restarts it on both
- [ ] Get apps installs and removes an app on both, and is hidden when no package service exists
- [ ] No Kore Ink binary links to a systemd library directly (D42: what libinput and libseat link is the distribution's choice)
- [ ] On one other distribution (Fedora or Arch), Kore Ink builds and opens a book without code changes
