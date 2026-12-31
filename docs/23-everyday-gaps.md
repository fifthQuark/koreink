# 23 Everyday gaps

**Version 2, step 11** (`docs/20`): Wi-Fi sign-in pages, notifications, screenshots, SD cards, time zone while
traveling, and books by cable where the device allows it.

This is the design document that `docs/05` asks for before notifications, screenshots and books by cable start.
SD cards and the time zone have no drawn pages and no design yet either, so they are here too. Wi-Fi sign-in
pages are built (D106, from `docs/18` and `WifiSignIn.png`). Show this to the owner, then draw the pages in
`docs/design/` before building. **Questions for the owner** are at the end; each section says what it assumes
until they are answered.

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
one fast refresh of that strip only. It stays until it is tapped (opening the app, or the notification's own
action), swiped up, or the page is turned, so the screen is not redrawn just to take it away. A bell in the top
bar, with a count, opens the list in quick settings, newest first, with Clear All. Nothing makes a sound or
flashes.

**How.**
- **The shell is the notification server** (`org.freedesktop.Notifications` on the session bus), so no other
  daemon draws over the e-ink screen. It keeps the list in memory, and the last 50 in
  `~/.local/state/koreink/notifications.json` so a restart keeps them.
- **Which ones show as a banner:** critical ones always (Kore Ink's own battery and update messages are
  critical); normal ones unless the person is reading; low ones never, only in the list. "Reading" is what the
  shell already knows from Reading stats: a reader in front and not idle.
- **Quiet while reading** is on at first. Banners wait in the list, and the bell gets a dot. When the reader
  closes or goes to the back, one banner says "3 notifications while you read". Settings > Notifications has
  While Reading: Hold or Show.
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
saved. A banner says "Screenshot saved" with Open. Settings > Gestures can also give a gesture the action
"Take a Screenshot". Screenshots are in `~/Pictures/Screenshots`, named by date and time, and show in the sleep
picture chooser and in any picture app.

**How.**
- **The compositor takes it,** as `koreinkctl shot` already does, so it works over any app. The shell asks for it
  (a new `screenshot` request), and gets back the path.
- **Colors:** the picture keeps the colors apps drew (`--source`), so it looks right on another screen. A choice
  in Settings > Screen saves it "As the Screen Shows It", after the panel's color mapping and dithering, for
  someone showing how a page looks on e-ink.
- **Never in a picture:** the PIN pad, the permission dialog and the password field. The compositor draws those
  in a layer that screenshots leave out.
- **Reading mode:** no screenshots while locked, since the Pictures folder is not the reader's to write to.

## Books by cable

**What a person sees.** On a device that can do it, plugging into a computer shows "Connected to a computer"
with Just Charge and Share Books. With Share Books the computer sees a device named after this one, with a Books
folder (and the card, if one is in). Books added there appear in the Library when the cable comes out or the
computer is done. On a computer or tablet running Kore Ink, nothing changes.

**How.**
- **The device's data file says what its port can do** (`docs/04`): `usb = "mtp"`, `"mass-storage"` or `"none"`.
  A cable to a computer is told apart from a charger by the USB gadget's state (`configured`), not by the power
  supply, so a phone charger never asks.
- **MTP first.** With MTP the computer asks the device for files, and Kore Ink keeps its own storage mounted the
  whole time, so the two never write the same storage at once (`docs/05`). The responder is **umtprd** (GPL,
  run as its own program and never copied, `docs/14`), set up through the kernel's USB gadget (configfs) by a
  small root service, `koreink-usb`, that does only this. It shares `~/Books` and the cards, nothing else.
- **Mass storage** only where MTP cannot run. It shares a separate books partition, which Kore Ink unmounts
  first: while shared, Books and Library say "Your books are on the computer", reading stops, and Done (or the
  cable coming out) brings them back after a check of the file system.
- **Reading mode:** Share Books needs the PIN, since it opens every book to the computer.
- **KDE Connect's** file sharing (step 12) does the same without a cable, for devices whose port can do neither.

## Pages to draw

Once the answers are in: Storage and Time (with a card), Time Zone (countries, cities, search), the notification
banner and list, Settings > Notifications, the screenshot banner, and Connected to a Computer. Each in light and
dark, English and Hebrew.

## Questions for the owner

1. **SD cards:** books on a card join the Library by themselves while it is in, without asking. Is that right, or
   should a card ask "Show this card's books?" the first time?
2. **Time zone:** is GeoClue (which sends nearby Wi-Fi names to BeaconDB) acceptable for Set Automatically, off at
   first? The other choice is no automatic zone at all: only a message when the clock's zone looks wrong.
3. **Time zone on Alpine:** may `koreink-start` gain `set-zone`, joining its outside review?
4. **Notifications:** quiet while reading on at first, and banners that stay until the next page turn: both right?
5. **Screenshots:** original colors by default, and none in Reading mode: both right?
6. **Books by cable:** umtprd (GPL, run as a separate program) and a new root service, `koreink-usb`, for MTP. Is
   adding that service acceptable, or should books by cable wait for KDE Connect?
