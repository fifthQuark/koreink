# 03 Refresh policy and the driver boundary

## Who does what

| Job | Owner | Interface |
|---|---|---|
| Panel power, voltage, waveforms, temperature | Kernel driver | none, invisible to the DE |
| Showing a frame | Kernel driver | KMS atomic commit with damage clips |
| Touch, pen, buttons (including page turn buttons, `docs/04`) | Kernel driver | evdev, read through libinput |
| Battery | Kernel driver | `/sys/class/power_supply`, or UPower |
| Front light | Kernel driver | `/sys/class/backlight`, set through logind |
| Suspend, power button | logind, or elogind on systems without systemd | D-Bus, same interface |
| Wi-Fi, Bluetooth | NetworkManager, BlueZ | D-Bus |
| Color mapping and dithering | **DE** | `inkmap` |
| *When* to redraw and what quality is wanted | **DE** | refresh policy |
| *How* to perform that refresh | Kernel driver | optional adapter passes the hint |

A driver that provides normal KMS and evdev devices is enough to run Kore Ink. Refresh adapters
then improve the result. A device with no KMS display needs a presenter bridge (below).

## Why adapters exist

KMS can say which areas changed. It has no standard way to say "fast and rough" or "clean and
slow", so each e-ink driver invents its own. For example, the PineNote's `rockchip_ebc`
driver uses module parameters under `/sys/module/rockchip_ebc/parameters` and custom ioctls,
and its kernel forks differ from each other.

An adapter is a small separate program that turns generic hints into those calls. The
compositor never opens a vendor interface. If KMS gains a standard property for this, use it
in the compositor and retire the adapters.

### Adapter protocol

The compositor listens on `$XDG_RUNTIME_DIR/koreink-refresh.sock` (mode 0600), JSON lines.

    adapter -> {"hello":1,"driver":"rockchip_ebc","classes":["fast","text","quality","full"]}
    koreink   -> {"id":7,"class":"text","why":"typing","color":false,"rects":[[0,120,1404,60]]}
    adapter -> {"id":7,"ok":true}

- `why` (optional) says what caused the refresh: `typing`, `motion`, `pen` (also the mouse cursor moving, D96), `menu`, `page`, `settle`,
  `wake` or `switch`. `color` (optional) says whether the changed area has color. Adapters use them to
  choose between waveforms of one class, such as DU or A2 for `fast` and GL16 or GCC16 for `text`
  (D46). Adapters ignore fields they do not know.
- `{"mode":"auto","app":"org.example.App","pen":false,"pen_boost":true}` (no reply) is sent when the mode in use or the app in front
  changes, for drivers that keep settings per app. `pen` is true for an app set for pen drawing in the Screen panel
  (D102): the driver should be ready for the pen from the start, rather than switching at each pen-down.
  `pen_boost` is false when the owner turned off extra speed for the pen (D108): the driver should then not keep the
  processor or the panel's power ready while the pen is only near.

- Send the hint **before** the matching commit and wait up to 5 ms for the reply. On timeout,
  commit anyway. After 3 timeouts in a row, stop waiting until the adapter reconnects.
- The adapter runs with only the permissions it needs, through a udev rule or a dedicated
  group. It never needs root, and the compositor gains no extra permission.
- `adapters/none` logs the hints and is used in tests.

### Presenter bridge, for devices without KMS

Some vendor kernels offer only `/dev/fb0` plus private ioctls. There the compositor runs without
a KMS output and hands finished frames to a bridge, which stands in for the missing driver.

    bridge -> {"hello":1,"driver":"...","present":true,"width":W,"height":H,"stride":S,
               "classes":["fast","text","quality","full"]}
    koreink  -> {"buffer":0}                      + a sealed memfd, sent once per buffer
    koreink  -> {"id":8,"present":0,"class":"text","rects":[[...]]}
    bridge -> {"id":8,"done":true}              the driver has finished reading the buffer

- Use two buffers. Never write to one before its `done`. Notes from KOReader testing say that
  on Kindle color panels the driver reads the framebuffer later, in its own thread, so early
  reuse corrupts the picture.
- The bridge copies pixels and calls the driver. It never maps color, dithers or decides policy.
- If the bridge dies, keep the session, restart it, then draw everything.
- `adapters/none --present` writes frames to PNG, so this path is tested without hardware.

## Refresh classes

| Class | Meaning | Typical waveform | Use |
|---|---|---|---|
| `fast` | Two levels, some ghosting | A2, DU | Scrolling, typing, pen, drag |
| `text` | All levels, no flash | GL16 | Page turns, menus |
| `quality` | All levels, best grays | GC16 | Pictures, screen after it settles |
| `full` | Whole screen flashes clean | GC16, full | Clearing ghosts |

If an adapter lacks a class, use the next one down. With no adapter, all classes become plain
commits and the driver decides.

## Policy

Defaults live in the profile's `[refresh]` section and are starting points to tune on
hardware.

```ini
[refresh]
min_interval_ms = 120      ; collect changes for at least this long between commits
motion_count = 3           ; this many large changes ...
motion_window_ms = 600     ; ... within this time means motion
motion_area = 0.10         ; "large" is this share of the screen
settle_ms = 400            ; quiet time before the high-quality redraw
full_after_area = 12.0     ; full refresh after this many screens' worth of change
policy = desktop           ; desktop | driver: the driver picks waveforms itself (D46)
clean = driver             ; driver | blank | flash: a full refresh commits plain screens first (D79, D83)
clean_hold_ms = 0          ; how long each plain screen stays; 0 is settle_ms, at least 200
```

1. **Collect.** Gather changes for `min_interval_ms`. After an idle period, draw at once so
   that taps feel immediate.
2. **Classify.** Only the mouse cursor moved: the pen's path, `why` `pen`, drawn at once and `fast`
   (in every mode), settled after the mouse rests; under `policy = driver`, what a pen stroke gets there (D96).
   Only two-level changes: `fast`. Motion detected: `fast`, mapped with
   `Quality::Fast1Bit`. Large multi-level area: `quality`. Otherwise: `text`.
3. **Settle.** After `settle_ms` with no change, redraw fast areas in full quality.
4. **Clear ghosts.** Add up the changed area. Past `full_after_area`, request one `full`
   refresh at the next natural break: page turn, app switch or going home. Never while the
   person is typing or drawing.
5. **Modes**, for one app or all apps:

   | Name on screen | `set-mode` | Behavior |
   |---|---|---|
   | Crisp | `quality` | Never uses `fast`, except where only the mouse cursor moved |
   | Balanced (default) | `auto` | Rules 1 to 4 |
   | Fast | `fast` | Motion rules start at once and settling waits longer |
   | Fastest | `fastest` | Always two levels, never settles by itself |

   "Full clean every N pages" replaces `full_after_area` for readers. Modes a panel cannot do are left out.

`cfa` and `palette` need separate tuning. Color pages usually need cleaning more often, and
multi-ink panels can take much longer to update. For `palette`, disable motion mode unless
the profile states that the panel has a fast waveform.

The policy must be a pure state machine: `(state, event, time) -> (state, actions)`. Tests
can then replay event logs without a display.

## Avoiding double processing

Some drivers already dither, convert to gray or trigger automatic full refreshes. Doing it
twice causes noise and extra flashing.

| Driver feature | Set in profile | DE behavior |
|---|---|---|
| Dithers by itself | `dither = driver` | Gamut fit only, output 8 bits per channel |
| Applies the filter pattern | `output = rgb` | No mosaic step |
| Its own automatic full refresh | `full_after_area = 0` | DE never schedules `full` |
| Picks a waveform for every update by itself, and keeps it working well | `policy = driver` | DE sends hints, modes and natural breaks only; no motion or settle rules (D46) |
| Picks waveforms from what changed, and has no clean command | `clean = flash` (or `blank`) | A full refresh commits a black screen and a white one (`blank`: white only), each held for `clean_hold_ms`, then the whole picture again, so every pixel is driven to both ends and redrawn (D79, D83) |

Prefer turning the driver's feature **off** and letting the DE own it, because only the DE
knows when a page was turned. Never leave both on.

## What is known about `rockchip_ebc`

From public docs and search excerpts. **Check it against the driver source before writing the
adapter.** Two of the project pages could not be opened while preparing this.

- Parameters include `bw_mode`, `bw_threshold`, `auto_refresh`, `refresh_threshold`,
  `refresh_waveform`, `default_waveform`, `direct_mode`, `split_area_limit` and
  `panel_reflection`.
- `default_waveform`: 0 RESET, 1 A2, 2 DU, 3 DU4, 4 GC16, 5 GCC16, 6 GL16, 7 GLR16, 8 GLD16.
- An ioctl triggers a global refresh.
- The `hrdl` fork uses per-area hints combining bit depth, threshold or dither, and redraw
  (for example `Y4|T|R`). One project reports that a DU4 update cannot be interrupted, which
  makes scrolling lag.
- Its guide lists as a topic a full refresh after every waveform switch.

Sources: <https://pndeb.github.io/pinenote-tweaks/user_guide/>,
<https://git.sr.ht/~phantomas/pinenote-service>,
<https://github.com/blockeditor-org/be3/pull/592>,
original driver series:
<https://lore.kernel.org/all/20220413221916.50995-1-samuel@sholland.org/>

## Test devices

Both device lines are possible, but they are very different. **Try the Boox first.**

| | Boox | Kindle |
|---|---|---|
| Standard display driver (KMS) | A community port has one for the **Palma 2** only | No. Vendor framebuffer and ioctls |
| Way in | Replace the OS over Qualcomm EDL | Jailbreak, then run beside Amazon's system |
| Works with Kore Ink through | KMS, optional refresh adapter | Presenter bridge |
| Main risk | A bad flash can brick it. Back up all partitions first | Firmware updates can close the jailbreak |

**Boox.** `archeinkphone` is an unofficial Nura (formerly postmarketOS) port for the Palma 2 (Snapdragon SM6350,
black and white). Its DRM panel driver has runtime parameters such as `refresh_mode`,
`refresh_fast_mode`, `refresh_settle_ms` and `refresh_now`. Two consequences:
- The driver runs **its own** burst and settle policy. Turn that off or down when Kore Ink's policy
  is active, following "Avoiding double processing".
- Success on a Palma 2 says nothing about other Boox models. Onyx does not publish its kernel
  source, so each model needs its own port. One project reports that the color Note Air 4C ships
  with an unlocked bootloader, which helps, but it still runs Onyx's Android kernel.

**A useful shortcut:** Kobalt, another reading app, already runs on jailbroken Kindles and on Android, including
refresh code for Boox. Try it on the device first. It shows quickly whether the screen and touch
are usable, before any Kore Ink porting. Its docs list Scribe models as finger touch only.

**Kindle.** A jailbreak gives root on Amazon's Linux; on most models the OS cannot be replaced.
Kore Ink would run in a chroot with Amazon's interface stopped. Before writing code, check on the
actual model:
1. Is there a jailbreak for its exact firmware? Turn off updates first.
2. Is the kernel new enough for `memfd`, and is there enough free memory? The first Scribe was
   reported with a 4.9 kernel and 1 GB.
3. Can touch and pen be read from `/dev/input`? A chroot may lack udev and logind, so the
   compositor needs an option to open listed input devices directly.
4. Which ioctls does the display use? Newer models use `hwtcon`. FBInk, KOReader and Kobalt's
   Kindle host (`src/hosts/kindle/qpa`) are the working references. Respect their licenses.
The Colorsoft models are the likeliest route to a color test, but early KOReader testing on the
Scribe Colorsoft reported heavy ghosting in color. Expect separate tuning.

Installing apps (`docs/08`) works in the chroot too, because it uses that chroot's own package manager.

Do not make jailbreak or unlock tooling part of this project.

Links: <https://github.com/Asphacean/archeinkphone>, <https://github.com/kylesmile/open-boox>,
<https://github.com/koreader/koreader/issues/16173>, <https://github.com/NiLuJe/FBInk>

## Adding a device

1. Boot a kernel where the panel appears in `/sys/class/drm` and touch works in
   `libinput debug-events`.
2. Run with `generic-mono16`. Confirm orientation, scale and touch alignment.
3. Write a profile, measuring colors if possible.
4. Only if the driver has refresh controls, write an adapter.

No panel in `/sys/class/drm` means either kernel work, which is outside this project, or a
presenter bridge. No color e-reader with a usable KMS driver was found while preparing this.
