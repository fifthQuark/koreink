# Kore Ink

A Linux desktop environment for e-readers and e-ink tablets. One codebase serves
black-and-white panels and limited-range color panels. It is a Wayland compositor, a
color-mapping library and a touch shell, written in Rust.

## Read before coding

1. `docs/00-decisions.md`: what is decided, what is assumed, what still needs the owner
2. `docs/01-architecture.md`: processes, frame path, repo layout, control socket
3. `docs/02-color-mapping.md`: the core algorithm, panel profiles, test values
4. `docs/03-refresh-and-drivers.md`: refresh policy and the line between DE and drivers
5. `docs/04-shell.md`: screens, gestures, visual rules
6. `docs/06-pen.md`: stylus input
7. `docs/07-readers.md`: choosing a reader, and the default one
8. `docs/08-apps.md`: running and installing other apps, and battery rules
9. `docs/09-distributions.md`: Debian and Alpine first, and staying portable
10. `docs/10-design.md`: UI toolkit, page templates, components, home and settings
11. `docs/11-theming.md`: theme files, shapes and shading
12. `docs/12-sources.md`: plugins, cloud storage, OPDS
13. `docs/13-plugin-protocol.md`: the plugin interface
14. `docs/14-licensing.md`: MIT OR Apache-2.0, and what may be built in
15. `docs/15-languages.md`: translation, scripts, right-to-left, fonts and typing. Applies from the first screen
16. `docs/16-porting.md`: bringing over apps made for Kindle, Kobo, PocketBook and reMarkable
17. `docs/17-reader.md`: the built-in reader's pages, features, dictionaries and plugins
18. `docs/18-users-and-first-start.md`: Linux users, Reading mode, PIN, permissions, setup and tour
19. `docs/19-library.md`: Library tab, series, collections, editing book details
20. `docs/20-versions.md`: **what belongs to versions 1, 2 and 3.** On the `v2` branch, build version 2, in the order the owner chooses (D92). Fixes for version 1 go to `main`
21. `docs/22-kde-connect.md`: phones and computers over KDE Connect, every feature and how it fits e-ink (version 2)
22. `docs/25-everyday-gaps.md`: SD cards, time zone, notifications, screenshots and USB (version 2, step 11)
23. `docs/05-roadmap.md`: milestones with acceptance checks, in the order given there

**Pictures of every screen are in `docs/design/`.** Read `docs/design/README.md` first. Look at the picture before building a screen, and compare your own screenshot with it afterwards.

## Hard rules

- **Stay inside the current version** (`docs/20`). Never add an item from a later version. Ask first, and say what would move out.
- **Name:** "Kore Ink" in text, `koreink` in code, packages and paths. Never "Kore" alone.
- **License: MIT OR Apache-2.0.** Never link or copy GPL or AGPL code into this repository (`docs/14`).
- **Reuse first.** Before writing a component, look for an existing one and record the result in
  the "New or reused" table in `docs/00`. New code is limited to what that table lists as new.
- **No book rendering code in this repository.** Readers are separate apps. The built-in one, `koreink-reader`, has its own
  repository and a GPL license, and nothing from it may be copied here (`docs/07`).
- **No hardware code in the DE.** Only standard kernel and system interfaces: KMS, libinput,
  power_supply, backlight, logind, NetworkManager. No vendor ioctls, GPIO, SPI, waveform
  files or device names in the compositor, shell or `inkmap`. Driver-specific code lives only
  in `adapters/`, as separate programs.
- **Every pixel shown goes through `inkmap`** (`docs/02`). No other place converts color.
- **One stage owns dithering.** If the profile says the driver dithers, the DE must not.
- **Dither patterns are tied to panel pixel position.** Mapping a small rectangle must give
  exactly the bytes a full-frame map gives there. No error diffusion in the live path.
- **Safe Rust by default.** `#![forbid(unsafe_code)]` in `inkmap` and `koreink-shell`. In `koreink`,
  `#![deny(unsafe_code)]` with one exempt module, `sys`. Each `unsafe` block there has a
  `// SAFETY:` comment. `koreink-gpu-check`, a program of its own, has it only where it opens the GPU (D109).
- **Input from outside never panics the compositor:** no `unwrap`, `expect` or unchecked
  indexing on client, socket or profile data.
- **Color is never the only signal** in the shell. Pure red and mid-gray map to almost the
  same shade on a B&W panel.
- **Debian and Alpine both work, always.** No dependence on systemd or glibc. CI builds and tests
  on both. Distribution differences live only in the places `docs/09` lists.
- **Nothing runs in the background without a reason written in `docs/08`.** No polling, no
  resident store or update service.
- **No animations** in the shell: no fades, slides, spinners, kinetic scrolling or blinking
  cursors.
- **Plugins and apps never mix.** A plugin extends Kore Ink and has no window or icon. An app has its own
  window and cannot add to Kore Ink's pages. Use the two words exactly this way in code, text and docs.
- **The plugin protocol stays general.** No service-specific fields, and no shell code that checks
  which plugin it is talking to (`docs/13`).
- **No DRM code of any kind** in this repository, its dependencies or its packages (`docs/12`).
- **Every language, from the first screen.** No text for people is written in code: it comes from the message files. No
  layout assumes left-to-right, a text length, or a Latin font (`docs/15`).
- **Rights come from Linux.** People are ordinary Linux users, and changes to the device go through polkit. The compositor and shell never run as root (`docs/18`).
- **Reading mode is the one exception: a lock on the user's own session.** The compositor enforces it. Never rely on the shell hiding a button.
- **Every control has a role and a translated name** when it is written, not later (`docs/10`).
- **Icons come from the Phosphor set** (`docs/10`). Never draw or generate an icon.
- **Components use theme tokens only**, never fixed colors, corners or borders (`docs/11`).
- **Do not invent panel data.** Profile values are measured, or marked `measured = false`.

## Working style

- Finish a milestone's acceptance checks before starting the next one.
- Everything must run without hardware: use the headless backend and `--simulate`.
- After a visual change, take a screenshot in the mono16 and cfa profiles and look at both.
- Smithay's API changes between releases, and its main branch differs from the published crate.
  Read the source of the pinned version (`cargo vendor` or docs.rs), not memory.
- **Document the feature, not the conversation.** Docs, decision entries, plans, code comments, commit
  messages and any other notes in this repository never quote or excerpt chats with the owner: no
  "the owner's answers", no messages in quotation marks. Say what was decided and how it works.
- Ask the owner before settling an item under "Open questions" in `docs/00`. If you must
  proceed, use the default given there and record that you did.

## Commands (create these in milestone 0 and keep them working)

    cargo build --workspace
    cargo test --workspace
    cargo clippy --workspace --all-targets -- -D warnings
    ./scripts/run-sim.sh mono16|cfa|palette6     # apps on a simulated panel, nested
    ./scripts/sheet-sim.sh mono16|cfa|palette6   # the test sheet alone, no compositor
    ./scripts/shot.sh out.png                    # screenshot of the mapped output
    ./scripts/vm/build.sh; ./scripts/vm/run.py out  # KMS check in a virtual machine
    python3 docs/reference/color_reference.py    # test values for inkmap (needs numpy)
