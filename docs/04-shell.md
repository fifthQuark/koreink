# 04 Shell

`koreink-shell` is an ordinary Wayland client. It uses the control socket and has no private
access to the compositor.

## Visual rules

- White background, black text, solid 2 px borders. No shadows, gradients, transparency or
  gray body text. Grays dither and look rough at small sizes.
- Body text at least 10 pt. Touch targets at least 9 mm, sized from the real panel ppi.
- Pressed state: invert the control. It needs only two levels, so it can use the `fast`
  class.
- Lists move by **page**, with previous and next buttons and swipes. No smooth scrolling.
- Selected, error and warning states always have an icon, text or border as well as color.
- Color is for book covers, app icons, theme colors and one accent. The layout is identical with color off.
- One user action should cause one redraw. Load data first, then show the finished screen.

## Bar (layer-shell, top edge, about 8 mm)

Indicators only: clock, and status icons for airplane mode, Bluetooth, Wi-Fi, front light and battery. People choose
which icons appear (`docs/10`). The clock updates once a minute and is skipped while a reader is open full-screen.
Tapping the bar opens quick settings.

Everything that is not an indicator shows only after a swipe down from the top, at the top of quick settings: the
current app's title, Home, Close and the on-screen keyboard. The Home tabs are part of Home, not the bar. The owner
chose this on 2026-12-24: a page shows its content alone until a menu is opened, as a book shows only its text.

## Screens

**Home.** Three tabs, Books, Catalog and Apps, and a settings icon. Layout, components and contents are in `docs/10`.

**Reader.** A separate app; see `docs/07`.

**Quick settings.** Tiles, actions and light sliders. Contents are in `docs/10`.

**Recents.** A plain list of names and icons. Live thumbnails would cost a full redraw.

**Sleep.** Draw what Settings > Sleep screen asks for (`docs/10`) with a `full` refresh, wait until it is done, then
suspend through logind. The picture stays without power. On wake, draw everything again.

## Gestures (handled by the compositor)

Each gesture has one action, chosen in Settings > Gestures. Standard set:

| Gesture | Name in the settings file | Standard action |
|---|---|---|
| Swipe down from the top | `edge-top` | Quick settings |
| Swipe up from the bottom | `edge-bottom` | Home |
| Swipe up from the bottom and hold | `edge-bottom-hold` | Recent apps |
| Swipe up, bottom right corner | `corner-bottom-right` | Screen panel |
| Swipe up, bottom left corner | `corner-bottom-left` | Back |
| Two-finger swipe down | `two-down` | Clean screen |
| Two-finger swipe up | `two-up` | Nothing |
| Two-finger tap | `two-tap` | Nothing |
| Slide along the left edge | `slide-left` | Nothing |

**Actions:** `none`, `home`, `back`, `recents`, `reading-mode`, `quick-settings`, `screen-panel`, `clean`, `next-refresh-mode`, `light`,
`dark`, `rotate`, `sleep`, `app:<id>`. A slide may also be set to `light-level` or `warmth-level`, which follow the finger.

- **Settings:** any gesture can be changed or turned off. "Edge size" is Small (3 mm), Normal (5 mm) or Large (8 mm).
  "Use gestures inside apps" (`in-apps`) set to Off keeps gestures to Kore Ink's own pages; the way out still works (D134).
  Each app can turn gestures off for itself in its details page, for drawing apps and games.
- **There is always a way out.** With gestures off, or no gesture left for Home, `edge-bottom` still means Home if it is
  drawn twice within 2 seconds. Tapping the bar always opens quick settings.
- **A gesture set to Nothing is not watched**, so the app gets those touches without delay.
- **Two-finger gestures belong to the app first.** Pinch zoom must keep working: only two fingers moving the same way, at
  least 20 mm, count as a swipe. While undecided, hold the touches for at most 150 ms, then pass them all on.
- **Back** sends the standard Back key (`XF86Back`). Apps that ignore it do nothing. In the shell it goes up a page.
- Each corner is a quarter of the bottom edge, at least 20 mm. The part between them means Home.
- The table is data: `~/.config/koreink/gestures.toml`, with `gesture = "action"` lines and optional `[app.<id>]`
  sections. The matcher is pure code in `policy`, tested with recorded touches. Plugins cannot add actions in version 1.

Pen strokes never trigger gestures, so writing near an edge is safe.
Touches that start elsewhere always go straight to the app. If a touch starting on an edge turns out not to be a gesture, pass the whole sequence on to the app.
Gestures give no moving preview; the result just appears.

**Press and hold** on an app: a finger held still for about half a second (moving less than 2 mm) becomes a right click
there, so apps open their menu with Copy and Paste. The touch is cancelled for the app first. Kore Ink's own apps and
KOReader keep press and hold for themselves; `hold-right-click = false` in `gestures.toml` turns it off everywhere (D79).

**Panels close when pressed outside.** A press anywhere but on quick settings (or the bar, which opens and closes it)
closes quick settings; a press anywhere but on the Screen panel closes the Screen panel.

**Full-screen apps** get the whole screen, and the bar is hidden while one is in front. Quick settings still opens with
the swipe from the top.

Keyboard: Super (home), Super+Tab (recents), Super+R (refresh), Super+Q (close).

## Mouse and touchpad

A mouse or touchpad works in every app, as on a desktop: apps get the pointer, buttons and wheel through `wl_pointer`.
Kore Ink adds what an e-ink screen needs (D96):

- **The cursor shows only while a mouse or touchpad is used.** It appears when a connected one moves or clicks, and goes
  when a finger or the pen touches the screen or the last one is unplugged. Without a mouse or touchpad there is never a
  cursor, whatever else sends pointer events. It is drawn by the compositor, above everything, from the system's cursor theme, without
  animation, about 4 mm tall, and larger with Size of everything.
- **The cursor moves the way pen strokes are drawn.** When only the cursor changed, it takes the stylus's path: drawn at
  once, `fast` with reason `pen`, in every mode, so drivers give it their pen fast path; what it passed over is redrawn in
  full quality once the mouse rests.
- **Edges.** Pushing the pointer on past the top edge (about 10 mm more, within a second) does what `edge-top` does, and past
  the bottom edge what `edge-bottom` does. Clicking the bar opens quick settings, as a tap does.
- **In Kore Ink's own pages** the wheel turns the page, one page per notch, and never scrolls. A right click does what
  press and hold does. Nothing changes when the cursor passes over a control: a hover highlight would cost a refresh.
- **Settings > Mouse and Touchpad**, shown while one is connected: pointer speed, main button, natural scrolling, and tap to
  click for a touchpad (`~/.config/koreink/mouse.toml`).

## Page turn buttons

Built-in buttons, Bluetooth page turners and volume keys are all key presses to Linux. The compositor turns them into two standard keys, so **apps need nothing special**:

| Meaning | Sent to the app |
|---|---|
| Next page | `KEY_PAGEDOWN` |
| Previous page | `KEY_PAGEUP` |

KOReader's Linux version, the built-in reader, browsers and most document apps already use these.

**Devices disagree about their buttons, so never assume a code.** From KOReader's device tables:

| Device | Codes sent |
|---|---|
| Kobo with buttons | 193 previous, 194 next |
| Some Kindles, some PocketBooks | 104 previous, 109 next |
| Other Kindles | 104 **next**, 109 **previous**: the exact opposite |
| reMarkable 1 | 105 and 106, the ordinary left and right arrow keys |
| Bookeen | 158 and 407. Codes above 255 cannot be sent to Wayland apps at all |

**How a button gets its meaning**, first match wins:

1. What the person chose in Settings.
2. A data file for that input device, `/usr/share/koreink/buttons/*.toml`, matched on the name and IDs the kernel reports. It comes with the device's package.
   It also gives each button's place: which edge, and where along it. No device names in code.
3. The standard keys, if the device already sends them.

Translate codes before they reach the keyboard layout, and only for the device they came from. Page keys on an ordinary keyboard are left alone.

**Behavior**

- **In the shell:** the buttons turn pages of lists and grids. **In apps:** they go to the app in front. **With a menu or panel open:** they turn its pages if it has any, else do nothing.
- **Rotation: a button's job depends on where it is for the person now, not on which button it is.** Work it out again each time the screen turns:

  | The two buttons now sit | Next page is |
  |---|---|
  | One above the other | The lower one |
  | Side by side | The right one. The left one while a right-to-left book is open |
  | On opposite edges | The same rule: lower or right |

  Example, two buttons stacked on the right edge: upright, the lower one is next. Turned a quarter clockwise they are at the bottom, side by side, and the **upper** one is now on the right, so it becomes next. Turned a quarter
  the other way, the lower one ends up on the right and stays next. Upside down, the two change places.
  - A pair on each side is treated as two pairs. A single button is always next.
  - Buttons on a remote do not follow the screen.
  - The change happens together with the turned picture, never while a button is held down.
  - It follows the direction the picture is shown, also when rotation is locked or chosen for one app.
  - "Follow how I hold it" can be turned off.
  - **"Reverse the buttons"** is for people who want it the other way: next becomes the upper or left button. It is applied after the rule, so it stays reversed in every rotation. Off at first. Also asked in first start (`docs/18`).
    It is separate for this device and for each remote, and does not change tap areas.
- **Right-to-left books:** next is always the next page of the story. Only side by side buttons change places, as in the table.
- **One press, one page.** Send the first press at once, with no waiting for a possible double press. If presses come faster than the panel can draw, keep them in order and draw only the last page.
- **Holding** repeats, but no faster than the screen finishes: one repeat after each finished refresh. Or a hold does one action, see Settings.
- **While asleep** they do nothing, so a bag cannot turn pages. A setting lets them wake the device, without turning a page.
- **While the pen is writing** they still work. Buttons and touch at the same moment both count.
- A stuck button is ignored after 30 seconds until it is released.

**Settings > Pen, touch and buttons > Page turn buttons.** The row appears only if the device has such buttons, or a page turner or other key device is connected.

| Setting | Choices |
|---|---|
| Reverse the buttons | On, Off |
| Set up by pressing | "Press the button for next page", then for previous |
| Hold a button | Turn many pages, Next or previous chapter, or any gesture action |
| Follow how I hold it | On, Off. Shown with a small device that can be turned to see the result |
| Volume keys turn pages | Off, While reading, Always. Only if there are volume keys |
| Wake with a button | Off, On |

- Chosen buttons are saved for each device in `~/.config/koreink/buttons.toml`, so a remote is remembered when it reconnects.
- Next or previous chapter is sent as Control with the page key. The built-in reader understands it. Other apps may not, and the page says so.
- Set up asks for the buttons as the device is held at that moment. Upright, with the first press lower or to the right, this gives their places too. If it cannot tell, it shows a picture and asks which edge they are on.
- Set up also finds buttons nobody has described yet, so a new device works before it has a data file. Offer to save the result as a file to share with the project.

## Sleep, cover and battery

**Settings > Sleep and battery.**

**Cover.** Closing it sleeps, opening it wakes. Two switches, both On at first, shown only if the device has a cover sensor.

- Read it as a normal lid switch (`SW_LID`) through logind or elogind, and take over its handling with an inhibitor, so that nothing else suspends as well. A device that reports something else gets a line in its data file.
- Closing always wins: it sleeps even with a menu open, but waits for a running system update.
- Opening wakes only if closing put it to sleep, so the sleep picture chosen with the power button stays. After waking, "After sleep" (`docs/18`) applies.
- The device sleeps once the sleep picture is drawn: it waits for the clean refresh of the picture to finish
  (the compositor reports `cleaning`), then a moment for the panel (D83).
- When the device wakes while asleep under the closed cover (a wake the person did not make), it waits a moment for
  the cover to open, and otherwise sleeps again with the picture still shown (D83).
- With Sync Before Sleep on (Settings > Accounts), it also waits for a sync pass, up to 30 seconds (D84).
- Ignore changes shorter than half a second. A magnetic cover folded behind the device must not count as closed: check on real hardware, and offer the switch as the way out.

**Low battery.** The person decides when to be told: On or Off, First at (20%) and Again at (10%), in steps of 5. Again is always lower than First.

- Levels come from UPower. Each notice appears once until the device has been charged.
- The notice covers the bottom of the page, never the whole page, and waits for a page turn if someone is reading. Buttons: Change this, Keep reading.
- **At 3% it saves the place and turns off**, with the sleep picture and "Charge to continue". This cannot be switched off, because losing power while writing can damage files. While asleep, check the level when the device wakes by itself, if the hardware allows.

## Sync

Reading places, notes and reading statistics sync with **the person's own server**, one that speaks KOReader Sync or
CrossPoint Sync; Kore Ink names no server of its own or of another project (D84). Settings > Accounts signs in and
chooses what to sync, how often it syncs by itself (never, every 15, 30 or 60 minutes), and whether it syncs before
the device sleeps. Sync in quick settings runs it now. One pass runs at a time (`sync_run.rs`), through
`koreink-sync`, over KOReader `.sdr` folders. Kore Ink Reader keeps the open book's place in step too, with the same
two settings. With CrossPoint Sync, reading time goes both ways: this device's sittings go up as reading sessions,
and each book's time on every device comes back, kept apart from this device's own. Book status and
start and finish dates go both ways too, books with no cover get the server's, and the account's
history and totals are kept for Reading stats (D91).

## System updates

**Settings > About and updates.** One update for the whole system, at a time the person chooses. For now through Kore Ink's own root helper rather than the Get apps service, which is not built yet (D111).

- **Needs 40% battery, or 20% with a charger connected.** Checked before downloading and again just before installing. Below that, the button says "Charge first" and the page says how much is needed. These two numbers can be raised for a device in its data file, `/usr/share/koreink/update.toml` (D111).
- Download everything and check its signature first, so the network cannot break an update halfway. Check free space too.
- Needs an administrator's password. "Install at night while charging" asks once, when it is switched on.
- During installing: a full page with plain words and a percentage, no sleep, and "Keep it plugged in". It is drawn before anything is replaced.
- Reader app updates do not need this, except when they come with the system.
- **Now (D82, D90):** updates from koreink.org, read when the page opens, or from a file the person picks, both signed with a trusted key and installed through `koreink-update`. The site's update is downloaded and checked against the site's signed list first.
- **A power cut never leaves it halfway (D111).** Everything is downloaded first, then a journal is written and the packages are installed with the network off. If the power goes, the next start finishes the update from the downloaded packages, before the session starts. `scripts/power-cut.sh` tries this at each stage in containers; it still has to be tried on a real device, where what the kernel had not written is lost too.
- **Recovery (`docs/23`):** each update of Kore Ink is kept, and a version that does not start three times is replaced by the last working one at the next start.
- **After installing (D100):** Start Again restarts the device through logind, so the compositor, the adapter and the shell all run the new version. If logind refuses, or the device is still on 30 seconds later, the page says so and asks to turn it off and on with the power button.
- **Update channel (D97):** Settings > Update Kore Ink (a row of its own, no longer under About) > Update Channel, Normal or Testing. Testing also reads koreink.org/testing and offers the newest of both, with a warning that testing versions can have mistakes. Going back to Normal never installs an older version: the testing version stays until a newer normal one comes out.

## Helping ordinary apps

- Tell toolkits to stop animating: GTK `gtk-enable-animations=false` through the settings
  portal, the reduced-motion preference for web content, and cursor blinking off.
- Ship a light, high-contrast GTK theme. Test Qt apps too.
- Let people choose `quality` or `fast` per app from quick settings, and remember it.

## Untrusted files

For the library, the shell reads only a book's details (`docs/19`), from the EPUB's metadata file, in
safe Rust with a size limit and no external XML entities. Covers come from thumbnailer programs in
their own processes. Everything else is parsed by the reader, in its own process, so a crash there
closes the reader and not the session. A stricter sandbox can come later with bubblewrap.

## Budgets (targets to measure, not results)

- Compositor plus idle shell: under 150 MB of memory. Measure with the built-in reader open as well
- Tap to first change, before panel refresh time: under 100 ms
- Idle: no wakeups except the clock

## Acceptance checks for page turn buttons

- [ ] Recorded events from each row of the button table give next and previous correctly in the shell, the built-in reader and KOReader
- [ ] In all four rotations, for buttons on each edge, next is the lower or right one. Tested as a table of every combination, with "Reverse the buttons" on and off
- [ ] Turning the device while a button is held never turns a page the wrong way
- [ ] Ordinary keyboard keys are not changed
- [ ] A Bluetooth page turner keeps its setup after reconnecting and after a restart
- [ ] Volume keys change volume when the setting is off
