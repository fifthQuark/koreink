# 23 Everyday gaps

**Version 2, step 11** (`docs/20`): Wi-Fi sign-in pages, notifications, screenshots, SD cards, time zone while
traveling, and books by cable where the device allows it.

This is the design document that `docs/05` asks for before notifications, screenshots and books by cable start.
SD cards and the time zone had no drawn pages or design either, so they are here too. Wi-Fi sign-in pages are
built (D135, from `docs/18` and `WifiSignIn.png`). The owner answered its questions on 2026-12-31; the answers,
in their words, are at the end, and the sections below follow them.

The rules from the rest of Kore Ink hold for all of it: standard system services only, nothing waits for a
network, no timers while asleep (`docs/08`), Reading mode hides what it hides (`docs/18`), every page in English
and Hebrew, and every control named.

## SD cards

**What a person sees.** A card goes in: a short message, "Card added: 12 GB free", and its books appear in the
Library within seconds, marked with a card icon. Settings > Storage and Time lists the device and each card with
free space and size, and the card has Eject. The card comes out after Eject: its books leave the Library, and
their places, notes and status come back when it is put in again. It comes out without Eject: "The card was
taken out while in use. Use Eject next time, so no book is damaged."

**How.**
- **UDisks2** over D-Bus finds and mounts cards, as the person, under `/run/media/<user>/<label>`. It is
  packaged on Debian and Alpine, and its polkit rules already let the person at the device mount removable
  media. Where UDisks2 is missing, cards mounted by the system under `/media`, `/run/media` or `/mnt` are still
  found from `/proc/self/mountinfo`, without Eject.
- **Books on a card** are read from the whole card, as a book folder that is there only while the card is.
  They are not added to `book_folders`. The library keeps them by fingerprint (as today), so a card moved to
  another device and back keeps its places.
- **Downloads** still go to `~/Books`. Settings > Book Folders gains "Save Downloads to the Card" when a card is
  in, off by default.
- **Eject** unmounts and powers the card off through UDisks2. If a book from the card is open, the reader is
  asked to close it first; if it will not, Eject says which app holds it.
- **Reading mode:** card books show in Books and Library; Eject is in Settings, so it is locked like Settings.
- **Not done:** formatting a card, and cards encrypted with LUKS. Both are rare on a reader and easy to get wrong.

## Time zone while traveling

**What a person sees.** Settings > Storage and Time > Time Zone opens a list: a search box, then countries, then
cities in the chosen country (one step when a country has one zone). "Set Automatically" is above the list. The
clock and Reading stats follow the change at once.

**How.**
- **Names.** Zones come from tzdata's `zone1970.tab` and `iso3166.tab`. Country names are translated with the
  `iso-codes` package (on Debian and Alpine, with Hebrew); city names stay as tzdata writes them, in English,
  because no packaged list translates them.
- **Setting it** changes the system's zone, so every app, the lock screen and the logs agree.
  `systemd-timedated` (`SetTimezone`, asked through polkit) where it runs, which is Debian; on Alpine,
  `koreink-start set-zone <zone>` points `/etc/localtime` at the zone (it checks the name against tzdata first).
  `koreink-start` already needs the outside review `docs/05` asks for, so this joins it.
- **Set Automatically** is off at first, since it needs to know where the device is. When on, it uses
  **GeoClue** (the standard location service, on Debian and Alpine) only when Wi-Fi joins a network that was not
  used in the last day, and only if GeoClue's answer is a different zone. It never changes the zone while a book
  is open: it waits until the reader closes, or asks with a message "You seem to be in Lisbon. Use Lisbon time?"
  with Not Now and Change. GeoClue's Wi-Fi location sends the names of nearby networks to a location service
  (BeaconDB by default); the switch's note says so.
- **The clock itself** stays with the system's time service (`systemd-timesyncd`, or `chrony` on Alpine).
  "Set Time Automatically" shows only where Kore Ink can tell that one runs; with it off, Date and Time can be
  set by hand, for a device that is never online.

## Notifications

**What a person sees.** A banner at the top of the screen with the app's icon, its title and one line, drawn in
one fast refresh of that strip only. It goes back into the list by itself after 6 seconds, or the time the app
asks for, as on Android (the owner: "Notifications dont disappear by themselves", 2.0.2); critical ones, calls
and ones whose app asks them to stay wait until tapped (opening the app through the notification's own action,
or the list when it has none), swiped up, or another app comes to the front. A bell in the top bar shows that some wait; quick settings lists the
newest three with how many there are, and Clear All. Nothing makes a sound or flashes.

**How.**
- **The shell is the notification server** (`org.freedesktop.Notifications` on the session bus), so no other
  daemon draws over the e-ink screen. It keeps the list in memory, and the last 50 in
  `~/.local/state/koreink/notifications.json` so a restart keeps them.
- **Which ones show as a banner:** critical and normal ones, unless the person is reading; low ones never, only
  in the list.
- **Nothing but battery warnings while reading** (the owner). "Reading" is what the shell already knows from
  Reading stats: a reader in front and not idle. Every other notification, critical ones from apps and Kore
  Ink's own update messages included, waits in the list, and the bell gets a dot. When the reader closes or goes
  to the back, one banner says "3 notifications while you read". This is not a setting.
- **Per app:** Settings > Apps > an app > Notifications: Show, List Only or Off. This lands with Apps (step 5);
  until then every app is Show.
- **Reading mode** keeps banners and the list, with the title only and "Unlock to read" for the text (the
  `docs/18` item that is not yet built). Actions need the PIN.
- **Kept small:** body text is plain (markup removed), images are not drawn, at most two action buttons, and
  `replaces_id` updates a banner in place. Sounds, hints for position, and persistence beyond 50 are ignored.
- **Sleep:** a notification never wakes the device. Ones that came while asleep are in the list on waking, with
  one banner for the newest critical one.
- **KDE Connect** (`docs/22`) will feed phone notifications into the same list.

## Screenshots

**What a person sees.** "Screenshot" in quick settings: the panel closes, and a second later the screen is
saved. A notification says "Screenshot Saved" with the file's name, and Open where a picture app is set. Settings >
Gestures can also give a gesture the action "Screenshot". Pressing the power button and Page Down together takes
one too, as on Android (D147); the switch "Power and Page Down" on Settings > Screen > Screenshots turns it off. Screenshots are in `~/Pictures/Screenshots`, named by
date and time ("Screenshot 2027-01-01 10-42-05.png", in the person's language), and show in the sleep picture
chooser and in any picture app.

**How** (built, D112; the buttons D147).
- **Power and Page Down (D147):** the compositor holds the power button's sleep until it is let go. If Page Down
  goes down while power is held, or power while Page Down is held, it asks the shell for a screenshot, and neither
  sleep nor another page follows. Power alone sleeps or wakes when let go; Page Down alone turns its page as it
  goes down, as before. Page Down is the button that turns forward with the device upright and a left-to-right
  book, whatever the rotation. The switch is `power_screenshot` in `buttons.toml`, on unless set false; off, power
  sleeps as it goes down, as before. The shell's rules still decide: no picture of the PIN pad, a permission prompt
  or while locked in Reading mode.
- **The compositor takes it,** with the `shot` request that `koreinkctl shot` already uses, so it works over any
  app. The shell chooses the path and asks for it.
- **Colors:** Settings > Screen > Screenshots chooses Original Colors or E-ink Look (the owner). Original Colors,
  the default, keeps the colors apps drew (`source`), so the picture looks right on another screen. E-ink Look
  saves what the panel shows, after its color mapping and dithering (`mapped`).
- **Never in a picture:** while the PIN pad or the permission dialog shows, no screenshot is taken, and a
  notification says why. The compositor has no layer that screenshots leave out, so refusing is simpler and as
  safe. An app's own password field shows dots, as it does on screen.
- **Reading mode:** no screenshots while locked, since the Pictures folder is not the reader's to write to.

## USB: books by cable and more

**What a person sees.** Settings > USB (the owner) chooses what the port does when a cable to a computer is in.
Only what the device can do is listed:
- **MTP:** the computer sees the device's Books folder and cards, and the device stays in use. The default.
- **USB Mass Storage:** the computer sees the books as a drive, faster and more reliable than MTP, while the
  device shows "Your books are on the computer" until the cable comes out or Done is tapped.
- **USB Network:** a small network over the cable, so the computer can reach the device (for SSH, KDE Connect
  or a plugin's web page) and the device can use the computer's internet if the computer shares it.
- **Drawing Tablet,** only on a device with a pen (the owner): the computer sees a pen tablet, and the pen draws
  in the computer's apps, with pressure and the side button. The screen shows a plain page with the computer's
  screen shape marked, and Done.
- **Other:** anything a plugin or an installed app adds, listed by its own name.
- **Charge Only.**

A charger never changes anything. On a computer or tablet running Kore Ink, the USB section is not shown.

**How** (built, D113).
- **The device's data file says what its port can do** (`docs/04`): `/usr/share/koreink/devices/NAME.toml`,
  matched on the device tree's `compatible` like the page buttons' files, with
  `[usb] can = ["mtp", "mass-storage", "network"]` and, for USB Mass Storage, `books = "/dev/disk/by-partlabel/books"`.
  Without a USB device controller (`/sys/class/udc`), as on PCs, there is no USB section. A computer is told
  apart from a charger by the controller's state (`configured`), not by the power supply; the shell looks every
  two seconds.
- **A small root helper, `koreink-usb`,** run through pkexec like `koreink-start`, sets up the kernel's USB gadget
  (configfs) and starts or stops what the chosen function needs. Its polkit action lets the person at the device
  do it without a password, as plugging in a phone does, and nobody else. It takes only names from its list,
  never a path or a command, except the folders MTP shares, which must be the caller's own, in their home or
  where their cards are mounted. Each choice first undoes the last. It joins the outside review in `docs/05`.
- **MTP** runs **umtprd** (GPL, run as its own program and never copied, `docs/14`, the Debian package
  `umtp-responder`) over FunctionFS, sharing the book folders and cards, nothing else, with files written as the
  person. Kore Ink keeps its storage mounted the whole time: the computer asks the device for each file, so the
  two never write the same storage at once (`docs/05`). The Library looks again when the computer leaves.
- **USB Mass Storage** makes a drive with nothing in it, so nothing changes until a computer is there. Then the
  helper unmounts the books partition and puts it in the drive, and the device shows "Your Books Are on the
  Computer" with Done. When the cable comes out, or Done is tapped (which takes the drive back even if the
  computer still holds it), the file system is checked and mounted again, and the Library looks again. If a
  book is open and the partition cannot be unmounted, a notification says to close it and plug in again.
- **USB Network** is the gadget's NCM function (Linux, macOS and Windows 11 know it without drivers). The device
  takes `10.55.0.1` and hands the computer an address through NetworkManager's shared mode (or sets its own
  address with `ip` where NetworkManager is not); Settings > USB shows the device's address while it is on.
  Nothing listens on it unless something the person turned on does.
- **Drawing Tablet** is the gadget's HID function with Kore Ink's own pen-digitizer report (tip, barrel button,
  in range, position, pressure), which Linux, macOS and Windows read without drivers. The helper gives the
  person the `/dev/hidgN` device; while a computer is there, the compositor sends the pen's events to it, after
  the calibration and pressure curve from Settings > Pen (`docs/06`), instead of to apps (`pen-out`, which takes
  only a `/dev/hidgN` character device). The page marks the computer's screen shape (16:9, 16:10, 3:2 or 4:3)
  as large as fits; the pen outside it is out of range on the computer. Touch and the page buttons stay with the
  device, so Done always works. KDE Connect's drawing tablet (step 12) does the same over Wi-Fi.
- **Other:** a package installs a small file in `/usr/share/koreink/usb/NAME.toml` with `function` (one of
  `acm`, `ecm`, `ncm`, `rndis`, `ffs`, `hid`), `program` and `[name]` with `en` and other languages. Only files
  and programs owned by root and writable by nobody else count, so a plugin installed for one person cannot
  give the helper something to run. Plugins that come as packages (`docs/13`) can ship one.
- **Reading mode:** while locked, the port only charges, and the choice comes back when it is unlocked, since
  anything else opens the books or the device to a computer. Asking for the PIN when the cable goes in waits
  for a later version.
- **KDE Connect's** file sharing (step 12) does the same without a cable.

## Pages

The design canvas is the owner's, so these pages are built with the shared components and tokens (`docs/10`,
`docs/11`) and shown as pictures, in light and dark, English and Hebrew, before each part is merged: Storage and
Time with a card, Time Zone (countries, cities, search), the notification banner and list, the screenshot choice
in Settings > Screen and its banner, Settings > USB with its states, and the Drawing Tablet page. The owner may replace any of them with
a drawing from the canvas.

## The owner's answers, 2026-12-31

1. **SD cards:** books on a card join the Library by themselves: "Join by themselves".
2. **Time zone:** GeoClue for Set Automatically: "GeoClue, off at first".
3. **Time zone on Alpine:** `koreink-start` gains `set-zone`: "Add it to koreink-start".
4. **Notifications:** "Dont show notifications during reading. Only battery warnings should be shown."
5. **Screenshots:** "have an option in settings between original colors and eink look". Original colors stays the
   default, and no screenshots in Reading mode, unless the owner says otherwise.
6. **USB:** "Add a usb section in settings. It can choose between various options. One should be MTP (allows
   browsing and using the device), USB Mass storage (allows browsing the device [faster and more reliable), USB
   Network (create a local network over usb), Other(allow plugins, apps, and other ways of adding features to
   show up here)". Then: "add (if the device has a stylus) using the device as a drawing tablet."
