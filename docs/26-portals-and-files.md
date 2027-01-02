# 26 Portals and Files

**Version 2, added by the owner on 2027-01-02:** "we need to implement portals/freedesktop stuff so apps can be used
properly", and "while working on the file picker create a files app that use the same base".

This is the design shown to the owner before building. Nothing here is built yet. It changes one line of `docs/00`'s
reuse table: "file manager: whatever the distribution offers" becomes Kore Ink's own Files app, at the owner's request.

The rules from the rest of Kore Ink hold for all of it: pages, not small dialogs; paging, never scrolling; no
animation; every page in English and Hebrew, right to left where needed; every control named; nothing in the
background without a reason in `docs/08`; Reading mode and the PIN enforced by the compositor (`docs/18`).

## What portals are, and what Kore Ink has today

Apps ask the desktop for things through `xdg-desktop-portal`: light or dark, fonts, a file to open, where to save, a
screenshot, keeping the device awake, permission for the camera or location. The portal program (LGPL, a separate
process from the distribution) passes each request over D-Bus to a *backend* chosen by
`/usr/share/xdg-desktop-portal/<desktop>-portals.conf`. Kore Ink talks to it only over D-Bus, so nothing is linked
and the licence stays MIT OR Apache-2.0.

Today Kore Ink sets `XDG_CURRENT_DESKTOP=KoreInk` but ships no `koreink-portals.conf` and no backend. Whatever the
distribution installed answers, usually GTK's backend, which reads GNOME's settings and GNOME Shell's services.
So today:

- **Dark mode never reaches apps.** Nothing writes `color-scheme`, and Kore Ink's own setting lives in `shell.toml`.
  The fonts from Settings > Fonts don't reach apps either (D63 "not yet").
- **Animations stay on** in GTK and Qt apps, against `docs/04` "Helping ordinary apps".
- **The file chooser is GTK's**: a small desktop dialog with a scrolling list and tiny targets.
- **Screenshots and keeping awake fail**: GTK's backend asks GNOME Shell and GNOME's session manager, which are not
  there. A video or audiobook app cannot stop the device from sleeping.
- **Permission questions** (camera, location, apps running in the background) come as GTK dialogs, not Kore Ink's.

## The plan in one paragraph

A Kore Ink backend, `org.freedesktop.impl.portal.desktop.koreink`, inside the shell, which is always running and
already owns notifications, the permission dialog, sleep and screenshots. It answers Settings, FileChooser,
Screenshot, Inhibit, Access and AppChooser. GTK's backend stays for the rest (Print, Email, Account, Notification),
which work as they are. The file picker and a new **Files** app are built on one shared base.

## Which portal, who answers

| Portal | Used by | Answered by | What Kore Ink does |
|---|---|---|---|
| Settings | Every GTK 4, libadwaita, Qt 6 and Electron app | **Kore Ink** | Light or dark, fonts, text size, no animation, high contrast, color on or off. Below |
| FileChooser | Open, Save, Save All, choose a folder, in any app | **Kore Ink** | The picker, below |
| AppChooser | "Open with" when several apps can open a file or link | **Kore Ink** | One page listing the apps, the default marked, the same page as Files' Open With |
| OpenURI | Opening links and files from apps | The portal itself | Uses the default apps and AppChooser above |
| Screenshot | Apps that take a screenshot (Rnote, drawing and note apps, bug reporters) | **Kore Ink** | Through the compositor's existing shot (D112), after asking. Below |
| Inhibit | Video, audio and audiobook players, downloads, presentations | **Kore Ink** | Keeps the device awake while the app asks. Below |
| Access | The portal's own permission questions: camera, location, background, screenshots without asking | **Kore Ink** | Kore Ink's permission dialog (`docs/18`), the same one polkit uses |
| Notification | Apps in Flatpak, GTK apps | GTK | GTK's backend passes them to Kore Ink's notifications (D112), which already work |
| Print, Email, Account | Rare on a reader | GTK | Work as they are |
| ScreenCast, RemoteDesktop | Video calls, screen sharing | **Not now** | The compositor has no screen capture protocol (`docs/25`); an e-ink screen would send a few frames a second. Apps get "not available" |
| GlobalShortcuts, InputCapture, Wallpaper, Background, Clipboard, USB | Few apps | **Not now** | No matching feature. Background requests still get Access's question |

`koreink-portals.conf`:

```
[preferred]
default=gtk
org.freedesktop.impl.portal.Settings=koreink
org.freedesktop.impl.portal.FileChooser=koreink
org.freedesktop.impl.portal.AppChooser=koreink
org.freedesktop.impl.portal.Screenshot=koreink
org.freedesktop.impl.portal.Inhibit=koreink
org.freedesktop.impl.portal.Access=koreink
```

**Packages:** `xdg-desktop-portal` becomes a dependency of `koreink-shell`, and `xdg-desktop-portal-gtk` a
recommended one (Debian) and a dependency (Alpine, which has no recommends), as D103 already expects. Both are in
Debian and Alpine. Without them apps behave as today.

**Starting order.** The shell takes the backend's name on the session bus before GTK starts, so the portal finds
Kore Ink the first time any program asks. If the shell restarts, the portal sees the name come back. Nothing new
runs in the background: the portal starts on demand, as D103 says, and the backend is part of the shell.

## Settings: what apps are told

| Namespace, key | Value | From |
|---|---|---|
| `org.freedesktop.appearance` `color-scheme` | 1 dark, 2 light | Kore Ink's dark mode, changed the moment it changes |
| `org.freedesktop.appearance` `contrast` | 1 high | On a black-and-white panel; 0 on a color panel with color on |
| `org.freedesktop.appearance` `reduced-motion` | 1 | Always: no animation (`docs/04`) |
| `org.freedesktop.appearance` `accent-color` | The theme's accent | The current theme (`docs/11`), in gray on a black-and-white panel |
| `org.gnome.desktop.interface` `font-name`, `document-font-name` | Kore Ink's font and size, and the book font when "Offer this font to readers" is on | Settings > Fonts (`docs/15`, D63) |
| `org.gnome.desktop.interface` `text-scaling-factor` | Kore Ink's text size | Settings > Size |
| `org.gnome.desktop.interface` `gtk-enable-animations`, `cursor-blink` | false | Always |
| `org.gnome.desktop.interface` `color-scheme` | `prefer-dark` or `default` | Dark mode, for GTK 3 and older apps |
| `org.koreink.display` `color` | true or false | Whether color is on (`docs/08`) |

- The same values go into GSettings when the schema is installed, for apps that read GSettings directly.
- **Light or dark for one app** (`docs/08`): the Settings portal is not told which app is asking, so it cannot answer
  each app differently. The per-app choice stays "not possible through the portal", as `docs/08` foresaw.

## The shared base: one browser for the picker and Files

A new crate, `koreink-files`, with no user interface: places (Home, Books, Downloads, Documents, Pictures, each SD
card and USB drive through UDisks2 as `docs/25` already does (D137), Trash, This Device for the whole file system),
listing a folder with folders first, sorting (name, date, size), filtering by type from the file's first bytes and
its name (as D93 does for plugins), and copying, moving, renaming, new folder and Trash through GIO. The shell's UI
parts (`ui/`) get one **browser page** built on it: a Folder row with the path (as `PickPicture.png` draws it),
then one page of rows, then Previous / 1 of N / Next. Pictures and covers show as a grid of pictures, as
`PickPicture.png` does. Names and paths are kept left to right inside Hebrew text where they are left-to-right.

Three users of the same page:

1. **The portal's picker** (FileChooser).
2. **The Files app.**
3. **Settings' nine pickers** (book folder, dictionary, update, plugin, sleep picture, theme, Reading mode folder,
   backup folder, backup file), which today each have their own code in `settings_tab.rs`. They move onto the
   browser page, so all three look and act the same.

## The picker (FileChooser)

- A full page over the app, drawn by the shell like the permission dialog, with the top bar. The app's title says
  who asked: "Open a file for Rnote". Back cancels.
- **Open:** tap a file to open it. When the app takes several, tap marks files and the bottom row reads
  "Open 3 Files". The app's file types show as a row, "Show: Pictures", with All Files as a choice.
- **Choose a folder:** Use This Folder, as Settings' folder picker does today.
- **Save:** a Name field at the top with the keyboard up, the folder below, and Save Here. A name that is taken
  asks "Replace "Notes.pdf"?". Save All (several files) chooses a folder.
- **The app's own choices** (the portal's "choices", such as an encoding) show as rows above the list.
- It opens in the folder the app asks for, or the last folder used by that app, or Documents.
- **Reading mode and the PIN:** while Reading mode is locked the picker opens only in the Reading mode folder and
  never leaves it, and Save is refused. While the PIN pad shows, a request waits until the person unlocks.

## The Files app

An app in Home > Apps, with its own window and icon (Phosphor's folder), like any other app: **Kore Ink Files**,
`org.koreink.Files`, program `koreink-files`. It opens on Places and uses the browser page.

- **Tap** a folder to go in, a file to open it with its default app (books go to the chosen reader, `docs/07`).
- **Select** (a button on the Folder row) marks files; the bottom row then offers Copy, Move, Rename, Send to a
  Phone (KDE Connect, when paired, D116), Move to Trash, and Details. **Paste Here** appears after Copy or Move.
- **New Folder**, **Sort** (name, date, size) and **Show Hidden Files** (off) on a More page.
- **Open With** for a file: the same page as the AppChooser portal, with "Always use this app".
- **Trash:** Move to Trash says "3 files moved to the Trash" with Undo. Trash has Empty Trash, which asks first.
- **Long copies** show a page with the file name and a percentage, updated at most every 2 seconds, and Cancel.
- **Outside the home folder** (This Device) files can be opened but not changed, unless Linux allows it.
- **Reading mode:** Files is an app, so it is locked like every other app.
- **Not now:** search, network shares, compressing and unpacking, and thumbnails of documents (pictures get them).

## Screenshot

- **Asked by the app (interactive):** a page "Rnote wants a screenshot" with Take Screenshot and Cancel. The shell
  hides the page, the compositor takes the shot (D112, in the colors apps drew), and the app gets the file, saved
  in Pictures/Screenshots like any screenshot.
- **Without asking (non-interactive):** the portal first asks through Access, "Allow Rnote to take screenshots
  without asking?", and remembers the answer in its own permission store.
- **Refused** while Reading mode is locked and while the PIN pad or the permission dialog shows, as D112 already
  refuses.
- **Pick a color** (the same portal): a page with the screenshot, tap a point, Use This Color.

## Keeping awake (Inhibit)

- While an app asks not to sleep or not to go idle, Kore Ink does not sleep by itself. Quick settings shows
  "Kept awake by Podcasts" with **Let It Sleep**, which ends the app's request.
- **The power button still sleeps**, always: the person's choice wins over an app's.
- When the app closes or ends its request, the idle timer starts again from zero.
- Logout and user-switch requests are noted but change nothing, since Kore Ink has no log-out question.
- `docs/08` gets a line: an app's request is the reason the device stays awake, shown in quick settings.

## Access (permission questions)

The portal asks before an app uses the camera, location, runs in the background or takes screenshots without asking.
Kore Ink shows these in its permission dialog (`docs/18`), with Allow and Don't Allow, the app's name and icon. The
portal remembers the answer; Settings > Apps > an app's page lists what it was allowed, with a way to take it back
(through the portal's permission store).

## Checks

- A test D-Bus session with `xdg-desktop-portal`, GTK's backend and a headless Kore Ink: every Settings key read
  through `org.freedesktop.portal.Settings`, and changed when dark mode, fonts or color change.
- The picker opened by a small test client through `org.freedesktop.portal.FileChooser`: Open one, Open several,
  filters, Save with a taken name, Choose a folder, Cancel; and Reading mode locked.
- Screenshot, Inhibit and Access through the portal, including the refusals.
- Files: copy, move, rename, Trash and Undo in a test home folder.
- Pictures of every new page in English and Hebrew, light and dark, at 1264 x 1680 and 600 x 800.
- Debian and Alpine, as always.

## Open for the owner

1. The two packages above as dependencies.
2. The Files app's name: "Files" in the Apps list (the plan), or something else.
3. High contrast for apps on black-and-white panels (the plan), or left to the apps.
