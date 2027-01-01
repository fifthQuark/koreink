# 06 Pen input

**Requirement (R5):** apps that support a stylus get a full Wacom-style pen. Every other app sees
a mouse, which the app toolkits already do.

## The path

```
pen hardware -> kernel driver -> evdev -> libinput -> koreink -> tablet-v2 -> app
                                             ^
                                         libwacom
```

**libwacom is a database, not a source of events.** It describes tablet models: size, built into
the screen or not, which pens. Position, pressure and tilt come from the kernel through libinput.
On Wayland, apps receive them over `tablet-v2`, usually through GTK or Qt. That protocol also gives
the app the device's vendor and product ID and path, so an app that wants extra details can look
them up in libwacom. Kore Ink must pass those values on unchanged.

Apps cannot normally read `/dev/input` themselves, and Kore Ink must not loosen those permissions.

## What the DE does

1. Take tablet events from libinput: proximity, tip, motion, pressure, tilt, distance, buttons,
   eraser. Keep pen and eraser as separate tools, as libinput reports them.
2. Map coordinates to the panel, including rotation. Never apply pointer acceleration.
3. Send tablet events to the surface under the pen. Nothing else: no mouse emulation in Kore Ink.
4. Once the tip is down, keep sending to that surface until it lifts.
5. **Palm rejection:** while the pen is in proximity, and for 200 ms after, cancel active touches
   and ignore new ones.

## Apps without pen support

No Kore Ink code is needed. The toolkits do the conversion:

- **Qt** makes a mouse event from any pen event the app did not handle.
- **SDL 3** makes mouse events from the pen by default. KOReader uses SDL.
- **GTK** treats a pen as a pointer unless the app asks for more.
- **X11 apps** get it through XWayland, once that is added.

One gap: Wayland itself does no conversion. An app whose toolkit does not know `tablet-v2` at all
gets no pen input, although finger touch still works. Do not solve this in advance. Test the apps
people really use, and only if one fails, consider compositor emulation. That would need a small
Smithay patch, because 0.7.1 does not reveal which clients support tablets.

## Devices libwacom does not know

libinput uses libwacom to learn whether a tablet is built into the screen. For an unknown e-reader
digitizer, install a `.tablet` description file in `/etc/libwacom/` and send it to the libwacom
project. Device data goes there, never in Kore Ink. Check a device with `libinput list-devices`,
`libinput debug-events` and `libwacom-list-local-devices`.

## Test and calibrate

Settings > Pen (built, D95). **The Pen row appears when libinput reports a pen (tablet tool) device. Calibrate Position
appears only for one built into the screen** (`INPUT_PROP_DIRECT`). A pen tablet plugged in by USB does not count for
calibration, since it is not tied to the screen, but it does show the test.

**Test page:** an area to draw in, and live values for pressure, tilt, tool (pen or eraser) and button. Values update at
most 5 times a second, in `fast` class. Values the pen cannot report are left out.

**Calibrate position:**

1. Five crosses, one at a time: near each corner, then the center. Tap each with the pen.
2. Fit an affine map (six numbers) by least squares. Five points leave some over, so a bad tap can be noticed: if one
   point is more than 3 mm from the fit, ask for that point again.
3. Show the average error in millimeters before and after, then Save, Try again or Cancel.
4. Apply it in the unrotated panel's coordinates, before rotation. Kore Ink applies it in the compositor for every device
   (D95), which docs allowed where a device takes no libinput calibration matrix.
5. Save per device, by vendor, product and name, and load it when the device appears. A reset button restores the default.

**A bad calibration must not trap anyone.** Cancel and reset always work by finger. A new calibration also undoes itself
after 15 seconds unless confirmed with the pen.

**Pressure:** Soft, Normal or Firm is a curve applied to pressure before it is sent to apps. Normal changes nothing.
**Side button:** Erase, Right click or Nothing. **Ignore hand while writing** turns the palm rule above on or off.

## Pen on e-ink

- Pen drawing uses the `fast` refresh class, limited to the area around the stroke, and skips the
  normal collecting delay.
- Do not schedule settle or `full` refreshes while the pen is in proximity.
- An app can be set for pen drawing in the Screen panel (D102), so a driver that picks its own waveforms is ready
  for the pen as soon as the app is in front, instead of switching at each pen-down.
- Anything that spends battery to make the pen faster obeys Faster Pen in the Screen panel (D108).
- Do not draw a cursor for the pen, except a small dot for apps that do not draw their own ink.
- Vendor systems often draw ink straight in the display driver. Going through an app and the
  compositor will feel slower. Measure it before promising a good writing experience.

## Acceptance checks

- [x] A recorded pen event log, replayed in the simulator, gives a tablet-v2 test client the same
      pressure and tilt values, with the right vendor and product ID
- [ ] The built-in reader, KOReader, a GTK app without pen features and the shell can all be used by pen alone,
      with no Kore Ink-side emulation
- [ ] One tap gives exactly one click in each of them
- [x] A palm touch during a stroke produces no input
- [x] Pen position is correct in all four rotations
- [ ] On hardware: pressure and eraser work in Xournal++ and Krita
- [x] A simulated pen that is shifted, scaled and slightly turned lands within 0.5 mm after calibration, in all rotations
- [x] A calibration made from random taps can be left without using the pen: it is refused, asked for again, or undone
      after 15 seconds; Cancel works by finger
- [x] With no pen device, Settings has no Pen row

## The app for handwritten notes

Test both on the first pen device, then keep one as the suggested app. Neither is part of Kore Ink.

| | Rnote | Xournal++ |
|---|---|---|
| Made with | GTK 4, Rust | GTK 3, C++ |
| For | Pen first, adapts to small screens | Desktop, many small toolbar buttons |
| PDFs | Marks them up | Marks them up |
| Files | Own format. Exports SVG, PDF and Xournal++ | `.xopp`, long used |
| Alpine | Packaged, 0.13.1 (17 MiB) | Packaged, 1.3.8 (4.7 MiB) |
| Debian | Not packaged in forky (checked 2026-12-28), so Flatpak | Packaged, 1.3.8 (9.0 MiB) |
| Risk | May draw with the graphics chip and scroll smoothly, which e-ink handles badly | Small buttons. Older toolkit |

Compare: delay from pen to line in `pen` mode, memory with a 50-page notebook, ghosting while writing, and whether the size setting makes buttons easy to tap. If the results are close, choose Rnote.
Writing inside books, and our own notebook app, are later steps (`docs/05`).
