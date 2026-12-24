# 16 Porting apps from other e-readers

**Goal:** a developer with a working app for a jailbroken Kindle, Kobo, PocketBook or reMarkable gets it running on Kore Ink in an
afternoon, and often by only adding one small file.

## How the others do it

| Device | How an app is started | How it is described | How it draws | How it is shared |
|---|---|---|---|---|
| **Kindle**, jailbroken | KUAL menu, or a script in the `documents` folder that looks like a book | KUAL: `config.xml` and `menu.json` in `extensions/`. Scriptlet: comment lines `# Name:`, `# Author:`, `# Icon:` | GTK 2 on X11 with a special window title, web pages (WAF, Illusion), or straight to the framebuffer | KPM packages with `manifest.json`, or copied files |
| **Kobo** (needs no jailbreak) | NickelMenu item, or KFMon, which watches for a picture being opened | A line in `.adds/nm/`, or an `.ini` file for KFMon | Straight to the framebuffer. Most close Kobo's own software first and start it again after | Copied to `.adds/`, or `KoboRoot.tgz` |
| **PocketBook** | Appears in the app list | None: the file is `applications/name.app` | PocketBook's `inkview` library | Copied files |
| **reMarkable** | AppLoad, inside the system interface | `external.manifest.json` with name, program, arguments and environment, plus `icon.png` | A shared picture through `qtfb`, or Qt pages | Vellum, which uses Alpine's `apk` |

What they have in common: **a folder with a program, a name and an icon.** What makes porting hard is not the packaging, but
that many apps draw and refresh the screen themselves with code for one device.

## How hard each kind is

| App is made with | Work needed |
|---|---|
| SDL, GTK 3 or 4, Qt 5 or 6, Slint, winit | Build for normal Linux. Remove device refresh code. KOReader already has such a build |
| GTK 2 (Kindle) | Build with XWayland, or move to GTK 4 |
| Web page (Kindle WAF or Illusion) | Open in a small web view. Calls to the `kindle` object must be replaced |
| `qtfb` (reMarkable) | None or very little, with the bridge below |
| Direct framebuffer, FBInk or `inkview` | Replace the drawing layer. If the app draws into one memory buffer, this is one file |
| Shell scripts that change the vendor system | Do not port. They have no meaning here |

Programs already built for these devices usually will not run as they are: they expect the vendor's libraries, and Alpine uses
a different C library. Plan on building again. Static programs (Go, or Rust for musl) are the exception.

## App folders

The common idea, kept. Copy a folder to `~/Apps/` over USB and it appears in Apps:

```
~/Apps/chess/
  app.desktop      # an ordinary .desktop file
  icon.svg         # and optional icons for dark and gray (docs/08)
  chess            # the program, or bin/, lib/ and so on
```

- `Exec=` and `Icon=` may be relative to the folder. Everything else is the normal standard, so the same file works in a
  distribution package later. The program starts with its folder as the working directory.
- The shell watches only `~/Apps`, one level deep, with inotify.
- **The first time, ask:** "Chess was copied to this device. It can read and change your files. Open it?" Ask again if the
  program file changes. No prompt for packaged apps.
- A program built for another processor, or missing a library, gives a clear message naming the problem, not a blank screen.
- Remove from device deletes the folder, and asks about the app's saved data separately.
- Some storage formats, such as FAT, cannot mark a file as a program. In that case start it from a copy in the cache.
- App folders do not update themselves. Packages stay the better way for finished apps.

## `koreink-port`

A small command for developers, run on a computer or the device. It reads a foreign app and writes a draft app folder:

    koreink-port ./myapp            # finds the kind by itself

| Reads | Takes from it |
|---|---|
| `external.manifest.json` | name, program, arguments, environment, folder, whether it uses `qtfb` |
| KUAL `config.xml` and `menu.json` | name, author, each menu entry that starts a program |
| Kindle scriptlet header | name, author, icon |
| KPM `manifest.json` | name, version, author |
| PocketBook `.app` | file name |

It then reports what still needs work: processor type, missing libraries, and use of `/dev/fb0`, `mxcfb`, `inkview`, `lipc` or paths
such as `/mnt/us` and `/mnt/onboard`. It never changes the original and never runs it.

## `koreink-qtfb`: running reMarkable apps

AppLoad gives an app a block of shared memory to draw in and passes touch and pen back, over a local socket
(`/tmp/qtfb.sock`, with the app's number in `QTFB_KEY`). A bridge can offer the same:

- An ordinary Wayland program. It starts the app, shows its memory in one full-screen window, and sends it touch, pen and keys.
- Changed areas become damage, so Kore Ink's own refresh rules apply. Requests for a full refresh are passed on; other refresh
  requests are ignored.
- Offer the picture sizes the protocol defines and scale to fit, with a border. Prefer sizes the app chooses itself.
- Separate package, started only for such an app, never part of the compositor.
- AppLoad is GPL 3. Write the bridge from the protocol, not from its code. If that proves unrealistic, make it a GPL 3 program in
  its own repository, as with adapters (`docs/14`).

**Why only this one:** it is small, clean and meant for outside programs. Imitating a Kindle, Kobo or PocketBook would mean copying
private libraries and drivers that differ by model. KOReader shows the better way: one app with a thin layer for each device.

## What makes an app good on Kore Ink

Put this list in the porting guide:

1. Draw in ordinary RGB. No dithering, gray conversion or refresh commands: Kore Ink does all three.
2. Redraw only what changed, and nothing when idle.
3. No animation. Turn pages instead of scrolling.
4. Take the size and scale from the window. Do not use a table of device models.
5. Pen, touch and keys come from the toolkit. Do not open `/dev/input`. Page turn buttons arrive as Page Up and Page Down.
6. Save under the XDG folders, not beside the program.
7. Do not stop system services, control Wi-Fi, sleep or the front light. Ask through the standard services.
8. Follow the light or dark setting, and put text in message files (`docs/15`).
9. To close, exit. There is no vendor interface to start again.

A device with a warm and a white front light names the warm one in its default shell settings, `warm_light = "<name>"`,
where `<name>` is its folder in `/sys/class/backlight`. Without it, every light follows the Front Light slider alone and
there is no Warmth slider.

Developers test on a computer with `./scripts/run-sim.sh cfa -- ./myapp`, which shows the app as each kind of screen would.

## Helping other projects

- One app that works on several devices is better for everyone than a Kore Ink version. Suggest a "Linux" build beside the
  existing ones, and offer changes to the original project first.
- Vellum's recipes are close to Alpine's, so its packages for programs with source code are a good start for an `.apk`.
- Never pass on another project's app without checking its license.

## Acceptance checks

- [ ] A folder copied over USB appears in Apps, asks once, opens, and can be removed
- [ ] A program for the wrong processor and one with a missing library each give a clear message
- [ ] `koreink-port` makes a usable draft from a real example of each kind in its table
- [ ] A damaged or hostile description file cannot crash the shell, run a program or point outside its folder
- [ ] One unmodified `qtfb` program, built for the same C library, shows its picture and takes touch and pen
- [ ] KOReader's normal Linux package runs with no Kore Ink changes
- [ ] No porting program runs unless such an app is open
