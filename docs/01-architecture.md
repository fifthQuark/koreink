# 01 Architecture

## Parts

```
 apps (koreink-reader, KOReader)     koreink-shell (bar, library, settings)
          |  Wayland                      |  Wayland + control socket
          v                               v
 +------------------------- koreink (compositor) ---------------------------+
 |  windows and gestures -> combine (pixman) -> inkmap -> refresh policy    |
 +--------------------------------------------------------------------------+
     |  KMS: mapped frame + changed areas     |  refresh hints (optional)
     v                                        v
  kernel display driver  <--- driver API --- adapters/<driver>
```

| Crate | Responsibility |
|---|---|
| `inkmap` | Panel profiles, gamut mapping, dithering, simulation. Pure functions, no `unsafe` |
| `koreink` | The compositor, on Smithay, and the `koreinkctl` program. Modules: `policy` (refresh and gestures, pure), `ipc` (socket messages), `sys` (the only `unsafe`: buffer mapping, passing file descriptors) |
| `koreink-gpu-check` | A small program run once at each start: draws a page with the GPU and with the CPU and reports the times (D109). The only one with OpenGL |
| `koreink-shell` | Bar, library, apps, settings (gtk4-rs) |
| `koreink-plugin` | Starts plugins and speaks their protocol. Used by the shell and by `koreink-reader`, which may use it because it is MIT OR Apache-2.0 |
| `koreink-text` | Fluent message files, language fallback and the test languages (`docs/15`). Used by every program |
| `plugins/*` | Book sources: OPDS and rclone, plus third-party ones. Separate programs, started on demand (`docs/12`) |
| `adapters/*` | Refresh hints or frame presentation for one driver. Separate programs, only when needed |

These crates are enough. Split a module out only when something else has to depend on it. Readers
are separate apps and are not in this repository (`docs/07`).

## Smithay

Pin **smithay 0.7.1** (published 2026-12-16) exactly. The main branch has breaking changes and
newer modules that this release lacks. Read from the 0.7.1 source:

| Need | In 0.7.1 | Action |
|---|---|---|
| xdg-shell, layer-shell, decoration, viewporter, fractional scale | Yes | Use |
| text-input, input-method, virtual-keyboard | Yes | Use |
| tablet-v2: tablets, tools, pressure, tilt, distance, buttons | Yes | Use. No tablet *pad* support, not needed for e-reader pens |
| Software rendering (pixman), DRM dumb buffers, damage clips | Yes | Use |
| Idle notify, session lock | Yes | Use |
| Headless backend | No | Write a small one: a fixed-size output and a timer |
| Screen capture protocols | No (image copy capture is only on main) | `koreinkctl shot` first, protocol later |
| wlr-output-management | No | Not needed. Rotation and scale go through the control socket |

No library implements every Wayland protocol, and Kore Ink does not need them all. An app that
misses an optional protocol normally loses a feature rather than failing to start.

## Frame path

1. A client commits, and Smithay's damage tracker records the changed area.
2. The scheduler decides whether to draw now or wait (`docs/03`).
3. The windows are combined with pixman into a **shadow buffer**, a CPU-readable XRGB8888 buffer that is
   never shown. Never scan out a client buffer directly, which would skip mapping.
4. `inkmap` converts the changed rectangles from shadow to **mapped buffer**. This works
   in panel pixel coordinates, after rotation and scaling, because dither positions and
   color-filter positions are physical.
5. Compare with the previously *shown* values and drop pixels that did not change. A shift
   from one gray to another that maps to the same level costs no refresh.
6. The policy picks a refresh class and sends the hint to the adapter, if there is one.
7. Present the mapped buffer: a KMS commit with damage clips for the rectangles that really
   changed, or a message to a presenter bridge (`docs/03`).

The output buffers may be reused in any order. Keep one persistent mapped frame in memory
and bring each output buffer fully up to date from it. Do not assume buffer age.

Frame callbacks go to clients only after a commit, so an animating app is slowed to panel
speed without needing to know about e-ink.

`koreinkctl shot` saves the mapped frame. `koreinkctl shot --source` saves the frame before mapping.

## Simulation

`--simulate` replaces the output with `inkmap::simulate(mapped)`: how the panel should look,
including its gray paper, weak colors and filter pattern. It works nested in a normal
desktop and headless. Also simulate refresh time (hold each frame for its class's duration)
and faint ghosting, both switchable. Without these, designs look better in development than
on a device.

## Windows

- One app is visible at a time, full-screen under the bar. There is no split view.
- Dialogs with a parent are centered above it. Popups follow xdg-shell.
- One window has focus. Home is the shell's own window, always at the bottom of the stack.
- Ask for server-side decorations and draw none. The bar shows the title and close button.

## Wayland protocols

Required: core Wayland, xdg-shell, layer-shell, xdg-decoration, tablet-v2, text-input-v3 with
input-method-v2 and virtual-keyboard (on-screen keyboards; squeekboard by default),
clipboard, viewporter, fractional-scale, cursor-shape, ext-idle-notify.
Reading mode (`docs/18`) is a state of the compositor, with a list of clients it may show. It is not the session-lock protocol, which hides everything.

Later: session-lock, image copy capture, XWayland for X11-only apps.

## Control socket

`$XDG_RUNTIME_DIR/koreink.sock`, mode 0600, one JSON object per line each way.

| Request | Effect |
|---|---|
| `{"cmd":"get-state"}` | Panel, real gray levels, color on or off, mode, rotation, windows, and `idle`: true after 5 minutes without touch, keys or pen |
| `{"cmd":"subscribe"}` | The same state again whenever it changes, plus `{"event":"ask","action":"quick-settings"}` when a gesture asks the shell for something (`docs/04` "Actions") |
| `{"cmd":"refresh"}` | Full clean refresh |
| `{"cmd":"set-color","value":"auto\|off"}` | `off` treats a color panel as grayscale |
| `{"cmd":"set-mode","value":"auto\|quality\|fast\|fastest","app_id":"..."}` | Refresh mode, for one app if `app_id` is given |
| `{"cmd":"set-tone","value":"natural\|vivid\|gray","strength":50,"contrast":50,"app_id":"..."}` | Color mode (`docs/02`) |
| `{"cmd":"set-app-mode","app_id":"...","value":"..."}` | Remembered per app |
| `{"cmd":"set-pen","value":true,"app_id":"..."}` | Pen drawing from the start, for one app or, without `app_id`, all apps (D102). Told to the adapter with the mode |
| `{"cmd":"set-pen-boost","value":false}` | Whether Kore Ink and the adapter spend battery on speed while the pen is near, for the whole device; on at first (D108). The state and the mode message report it as `pen_boost` |
| `{"cmd":"set-app-size","app_id":"...","scale":1.3}` | One app drawn larger or smaller than everything else, 0.5 to 3; 1 forgets it (D102, D104) |
| `{"cmd":"home"}`, `focus`, `close`, `rotate` | Window control |
| `{"cmd":"set-size","value":"small\|normal\|large\|larger\|largest"}` or `{"cmd":"set-size","scale":0.9}` | Size of everything: the output's fractional scale, 90% to 150% by name, or 0.5 to 2 as a number. The shell sends its own steps as numbers (`docs/10`, D80) |
| `{"cmd":"set-sleep-after","value":600}` | Ask the shell to sleep after this many seconds without input; 0 never (`docs/04`) |
| `{"cmd":"set-clean-every","value":12}` | Clean the screen fully every this many page turns in readers, 0 off (`docs/10`, Screen panel). The state reports it as `clean_every` |
| `{"cmd":"key","device":"gpio-keys","code":109}` | A pretend key press and release from an input device, for the simulator and tests. It goes through page button translation like a real one |
| `{"cmd":"type","text":"Hi, שלום"}`, `{"cmd":"type","code":105,"mods":["ctrl"]}` | Typing from a paired phone (D119): each character with the seat key that gives it, or the whole text through the app's text input when the keymap lacks one. `code` presses one Linux key instead; `mods` (`shift`, `ctrl`, `alt`, `super`) are held around it |
| `{"cmd":"touch","phase":"down\|move\|up","x":600,"y":400}` | A pretend finger at a panel point, for the simulator and tests. It goes through gestures like a real one |
| `{"cmd":"reload-pen"}` | Read `~/.config/koreink/pen.toml` again, after the shell changes it: pressure curve, side button, Ignore Hand While Writing and saved calibrations (`docs/06`, D95). Ends collecting taps and any calibration being tried |
| `{"cmd":"reload-gestures"}` | Read `~/.config/koreink/gestures.toml` again, after the shell changes it in Settings > Gestures: each gesture's action, Use Gestures Inside Apps (`in-apps`) and the edge size (`docs/04`, D134) |
| `{"cmd":"pen-calibrate","value":"start\|fit\|cancel"}` | Calibration (`docs/06`). `start`: pen positions pass unmapped while taps are collected. `fit` with `"points"`: five `[cross x, cross y, tap x, tap y]` in points of the turned picture; answers `device`, `before_mm`, `after_mm`, and either `redo` (the tap to make again) or `matrix` and `seconds`, the new map then being tried for 15 seconds. `cancel` drops it. The state reports `pen`: `devices` (`key`, `name`, `built_in`, `calibrated`), `collecting` and `trying` |
| `{"cmd":"pen","phase":"near\|down\|move\|up\|away\|press\|release","x":600,"y":400,"pressure":0.5,"tilt":[20,-10]}` | A pretend pen at a panel point, for the simulator and tests, built into the screen. It goes through calibration, pressure and the side button like a real one |
| `{"cmd":"mouse","do":"move\|move-by\|press\|release\|scroll",...}` | A pretend mouse, for the simulator and tests: `move` to `x`,`y` in panel pixels, `move-by` `dx`,`dy` in layout pixels (it can push against an edge), `press` or `release` a `button` (`left`, `right` or `middle`), or `scroll` by `notches`. It shows the cursor like a real one (D96) |
| `{"cmd":"reload-mouse"}` | Read `mouse.toml` again and apply it to mice and touchpads, after the shell changes it (D96) |
| `{"cmd":"reload-buttons"}` | Read the page buttons' data files and `buttons.toml` again, after the shell changes it (`docs/04`) |
| `{"cmd":"set-keyboard-layout","value":"us,il"}` | Use these XKB layouts for real keyboards now, switched with Alt and Shift when there are several (`docs/15`). At start the compositor reads `hardware_layout` from `~/.config/koreink/keyboard.toml` |
| `{"cmd":"learn-buttons","value":true}` | For "Set up by pressing": the next two key presses go to subscribers as `{"event":"button","device":…,"code":…}` and not to apps. Stops by itself after two presses or a minute; `false` stops it sooner. The state reports page buttons as `page_buttons`: `built_in` and `devices` (names), `follow`, `chosen` and `learning` |
| `{"cmd":"sleep"}` | As if the power key were pressed: the shell sleeps or wakes |
| `{"cmd":"cover","value":"open\|closed"}` | A pretend cover, for the simulator and tests. A real cover reaches the state the same way, as `"cover"` |
| `{"cmd":"reading","path":"/abs/book.epub"}` | A reader says which book it shows. Subscribers get `{"event":"reading","path":"...","app_id":"<app in front>"}` (`docs/10`, Reading stats) |
| `{"cmd":"page-turned"}` | An app turned a page by itself, such as a reader after a tap: a natural break like a page button (counted for "clean every N pages"), and the app's next picture is committed over the whole screen (D79) |

The state reports `cleaning`: true from a clean refresh's request until its picture is committed, plain screens
included, so the shell can wait for the sleep picture before the device sleeps (D83). It also reports, for each window, `fullscreen`: true when the app asked to fill the whole screen, which it then
gets, bar included; the shell hides the bar while such an app is in front. For the app in front it reports `app`, with
`app_id` and that app's own `mode` and `tone` where it has them (the Screen panel's This App). While a layer surface that
takes the keyboard on demand is open (quick settings, the Screen panel), each press goes to subscribers as
`{"event":"press","layer":"<namespace or null>"}`, so the shell can close a panel pressed outside (D79).

Replies are `{"ok":true,...}` or `{"ok":false,"error":"text"}`. Unknown fields are ignored.
A bad or very long line gets an error reply and never crashes the compositor. A slow
subscriber is disconnected rather than allowed to block.

## Configuration

- Panel profiles: `/usr/share/koreink/panels/*.ini`, overridden in `/etc/koreink/panels/`
- System defaults: `/etc/koreink/koreink.conf`; user settings: `~/.config/koreink/koreink.conf`
- A bad value logs the file and line, then uses the default. It never blocks startup.

**Choosing a profile:** explicit config, then a profile whose `[match]` fits the device-tree
`compatible` string or the output name, then `generic-mono16`. Drivers do not reliably
report panel type, so never guess color.

## Repository layout

```
Cargo.toml   workspace, exact version pins, Cargo.lock committed, shared lint rules
crates/      inkmap/ koreink/ koreink-shell/ koreink-plugin/ koreink-text/
adapters/    none/ (one folder per driver)
plugins/     opds/ rclone/ sample/
themes/      plain.toml and others
panels/      generic-mono16.ini  example-cfa.ini  example-palette6.ini
locales/     <language>/koreink.ftl (docs/15)
session/     koreink.desktop
packaging/   debian/  alpine/
ci/          Containerfile.debian  Containerfile.alpine, used by CI and scripts/ci.sh
xtask/       cargo xtask check: license lines, text in code, message files
fuzz/        cargo fuzz targets (from M1)
scripts/     ci.sh check.sh run-sim.sh shot.sh
docs/
deny.toml  about.toml  THIRD-PARTY.md  .github/workflows/
```

`koreink-text` was added in M0 (D40): every program shows translated text, so the loading code is shared.

## Failure behavior

- Shell crash: apps stay open. The compositor starts the shell and adapter itself, and restarts them,
  waiting longer after each crash. This needs no service manager.
- Adapter crash or absence: keep drawing without hints.
- Panel unplugged: keep running and draw everything again when it returns.
- Compositor crash: the session ends, so its parsers and socket need the most testing.
  Rust turns memory errors into panics, and a panic still ends the session.
