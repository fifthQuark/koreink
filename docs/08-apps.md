# 08 Other apps, installing them, and battery

**This document is about apps only.** An app is made for its own ends, with its own window and icon.
Plugins extend Kore Ink itself, have no window, and are covered in `docs/12` and `docs/13`.

## Running other apps

Any normal Linux app that supports Wayland runs full-screen, listed under Home > Apps
through its `.desktop` file. An app installed or removed by any route, a terminal included, comes or goes
there by itself, without starting Kore Ink again (D101). X11-only apps need XWayland, which comes later and starts only when such
an app does. Nothing has to be made for Kore Ink.

## Light, dark, color and gray

Each app can look different in four situations: light or dark, and color or gray. Two sides can set this.

**The person**, in the app's details page (hold its icon):

| Setting | Choices |
|---|---|
| Light or dark | System, Light, Dark |
| Color | System, Color, Gray |

Any combination is allowed. The page shows the app's icon in all four, with the current one marked. On a black-and-white
panel the Color row is hidden. The same page has screen mode, gestures on or off, battery use, who it is shown to, and uninstall.

**The app's maker**, with optional keys in its `.desktop` file:

```ini
Icon=example                     # required, as always. Used for light with color
X-KoreInk-Icon-Dark=example-dark
X-KoreInk-Icon-Gray=example-gray
X-KoreInk-Icon-DarkGray=example-dark-gray
X-KoreInk-Looks=light;dark;gray  # what the app's own pages support
```

**Icons may use shading and color.** Which file is used:

| Needed | Tried in this order |
|---|---|
| Light, color | `Icon` |
| Light, gray | `-Gray`, then `Icon` mapped to gray |
| Dark, color | `-Dark`, then `Icon` on a white tile |
| Dark, gray | `-DarkGray`, then `-Dark` mapped to gray, then `-Gray` on a white tile, then `Icon` on a white tile |

- Icons are never inverted, because that damages pictures. The white tile keeps a dark icon visible.
- Flat areas snap to the panel's real gray levels, so shading has no dots. Icons are mapped once and cached.
- Symbolic (one-color) icons take the text color. A maker who wants one good icon should use black outlines at least
  0.4 mm thick with light fills.

**How an app learns the current look:** the standard settings portal's `color-scheme` value for light or dark. Whether
color is on is published in the same portal as `org.koreink.display` / `color`, for apps that care.

**Limits, to test early in M4:**

- Gray for one app is certain: the compositor maps that app's window without color.
- Light or dark for one app is not. The portal value is meant for the whole system. Try in this order: answering the
  portal differently for each calling app, then a per-app setting at launch, which needs the app to be reopened. Show
  the choice only for apps where it works.
- An app with no dark version stays light. A later option could invert its page, but that also inverts pictures.

## Installing from the device

**Home > Apps > Get apps**, part of `koreink-shell`. Four functions: search, install, remove, update.

```
Get apps page -> PackageKit (Debian) or apk-polkit-rs (Alpine) -> apt or apk
      ^
      +-- AppStream data: names, descriptions, icons, categories
```

- **Packages come from the distribution.** They share libraries that are already installed, so they
  take less storage and memory than bundled formats. They also work on 32-bit ARM.
- Use the D-Bus service, never a root shell from the UI. The system asks for permission.
- Two backends behind one small Rust trait: search, install, remove, update, progress. Fedora, Arch
  and others that have PackageKit should then work with the first one. If neither service is
  present, hide Get apps and keep everything else working.
- An Alpine backend for PackageKit was in progress in 2026. If it ships, drop the second backend.
- Names and descriptions are shown in the person's language when AppStream or the `.desktop` file has them.
- **First view:** "Works well on e-ink", a short tested list kept as a data file, with search over
  everything else below it. Text and icon only, no screenshots, ratings or promoted apps.
- Get apps lists only packages with a `.desktop` file. Plugins are found under Settings > Plugins, which
  uses the same package service but its own page. Plugin packages identify themselves with AppStream's
  `addon` type, extending Kore Ink.
- Before installing, show the download and installed size. Warn when storage is low.
- Show progress as text, updated at most every 2 seconds.
- An app from outside the package manager still works if it installs a `.desktop` file, or as an app folder (`docs/16`).

### Who an app is for

Each app is **Just me** or **Everyone**. Pressing Install asks which. The switch "Ask this every time" is on. Turning it off makes the current choice the default.

**Settings > Apps > When I install an app, it is for:** Ask every time (at first), Just me, Everyone. Saved for each user. The switch changes this same setting. With a default, Install goes straight on,
and the page shows "For: Just me" with a Change button.

What the choice does depends on where the app comes from:

| Source | Just me | Everyone | Password |
|---|---|---|---|
| Distribution package | Installed once on the device, shown only to this user | Installed once, shown to all | Administrator's, for both |
| Flatpak, if turned on | `--user`, in the user's home folder | `--system` | Everyone only |
| App folder (`docs/16`) or a file | The user's home folder | A shared folder | Everyone only |

**apt and apk always install for the whole device.** For packages, "Just me" decides who sees the app. It does not stop another user from starting it in a terminal. Say so in the help text, and use "Show it to", not "Who can use it".
An app's data and settings are always separate, because they are in each user's home folder.

- **Where it is kept:** `/var/lib/koreink/apps/<desktop file id>`, a list of user numbers, readable by all. **No file means everyone**, so apps installed with apt or apk in a terminal behave as Linux users expect.
- **Writing it** needs a small helper, `koreink-app-scope`, started through polkit. A user may add or remove only themselves without a password. Changing it for others needs an administrator. The installer and this helper must ask for the
  password once together: try polkit's `imply` annotation, and test it on both distributions.
- **Change it later** on the app's details page, "Show it to". Going from Everyone to Just me removes it from other people's Apps, so ask first. Their data stays.
- **Get apps shows an app that is already there for someone else** as "Already on this device" with Add. No download and no password. Do not say who has it.
- **Uninstall:** if others have the app too, it is removed only from this user's Apps. An administrator can also choose "Remove from the device", which says that others use it. When the last user removes it, the package
  is uninstalled, with the administrator's password. If they cancel, it is only hidden.
- No app opens in Reading mode (`docs/18`), whoever it is for.
- **With only one person on the device** there is no question, and the app is for everyone. The settings row still works, for those who plan to add users.
- **A new user** sees the apps for everyone. **A removed user** is taken off every list, so a new user with the same number does not get their apps.
- Default apps, search and "Open with" use the same list. An app that is not shown is never started for a file.
- Plugins ask the same question. One copied to `~/.local/share/koreink/plugins/` is always just for that user, with no password.
- Other desktops on the same computer ignore these lists and show every package.

### Flatpak: optional, off by default

Flatpak has far more apps and no service of its own that must stay running, so its main cost is
storage and memory: each runtime is a second copy of many libraries. Offer it later as a switch,
"More apps (uses more storage)". Limits: Flathub builds only for x86_64 and 64-bit ARM, so it cannot
help on devices with a 32-bit system, and it may not work in a Kindle chroot.

## Battery rules

Shown pictures cost nothing on e-ink, so what drains the battery is waking up. In rough order of
importance:

1. **Suspend soon.** After a short idle time (default 3 minutes, setting), draw nothing new and
   suspend. The page stays on the screen. This matters far more than the choice of toolkit.
2. **Nothing resident for apps.** The package service starts on demand and exits when idle. Checking
   for updates happens when the user opens the page, or while charging if they turn that on.
3. **Hidden apps do not draw.** The compositor sends them no frame callbacks.
4. **Hidden apps can still use the CPU.** The compositor starts each app in its own process
   group and reads its CPU time from `/proc`, which works with any service manager. Show "used a lot of battery in the background" in Settings, with a Close button.
   An app that is playing sound is not a problem to report. Freezing hidden apps is possible later, but breaks downloads and sync, so do not do it by default.
5. **Wi-Fi off when unused**, as a setting: turn it off after a period without traffic.

Background activity allowed in v1: compositor, shell, one adapter if needed, and standard system
services. Anything else needs a line here saying why. Portals count as standard services: when xdg-desktop-portal and its GTK part are installed, the first program that asks starts them (the shell does, through GTK) and they stay for the session (D103). Source plugins (`docs/12`)
run only while in use. Sync by itself (D84) runs in the shell, and its timer wakes the shell only when a
pass is due, never more often than every 15 minutes, and only when the person signed in and chose it. Home > Apps follows installs and removals (D101) through GIO's watch on the desktop file folders, which
wakes the shell only when a desktop file changes: no timer and no polling. `koreink-connect`
(D130, `docs/22`) runs while the person has turned on Phones and Computers, so that a phone can reach the device: it has
no timers, announces itself only when it starts, when the network changes, after waking and while its page is open, and
otherwise waits for packets. It stops when turned off, in airplane mode and when the person's session ends.
`koreink-recovery boot` (D132, `docs/23`) runs once at each start of the device, before the login service: it does a
reset that was asked for, gives kept books to the first person, counts the start of a new version and goes back to the
last working one when that version failed three times, then ends. The shell waits one and two minutes after Home first
shows to count the start as finished and the version as working, once per start.
The update helper (`koreink-update`, D82, D111) runs only while the person looks for or installs an update, and
once at start, from `koreink-recovery boot`, when an update was stopped halfway, to finish it.

## Acceptance checks

- [ ] Install, open and remove an app from the tested list using touch only
- [ ] Network loss or a full disk during install gives a clear message and leaves a working system
- [ ] Five minutes after closing Get apps, no process of the install path is running
- [ ] Idle for 10 minutes with the screen on: `powertop` shows no Kore Ink wakeups except the clock
- [ ] A busy hidden app appears in the battery list
- [ ] Icons with one, two, three and four versions, and a black symbolic icon, are clear in all four looks
- [ ] An app installed for one user is missing from another user's Apps, search and "Open with", on Debian and Alpine
- [ ] Installing asks for the password once, whichever choice is made
- [ ] An app installed with apt or apk in a terminal is shown to everyone
- [ ] Uninstalling an app that someone else uses leaves it working for them
- [ ] A default of Just me, Everyone and Ask each work, and turning off "Ask this every time" saves the choice as the default
- [ ] Setting one app to Gray leaves every other app in color
