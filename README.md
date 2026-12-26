# Kore Ink

A reading environment for e-ink: a Linux desktop for e-readers and e-ink tablets, for black-and-white
and color panels. It is a Wayland compositor, a color-mapping library and a touch shell, written in Rust.

Status: version 1 is complete and merged, tagged `v1-canary` until it has run on a real device. The first device is the
Boox Go Color 7 Gen 2 running Nura (postmarketOS); the steps for that run are in `docs/plans/m5.md`. What version 1
holds, and what waits for versions 2 and 3, is in `docs/20-versions.md`; the milestones are in `docs/05-roadmap.md`,
whose "Future versions" table also lists what comes after version 1, such as a Page Turn Buttons page shaped by each
device.

## What version 1 does

- **Screen:** a Wayland compositor that maps every frame to the panel, black-and-white or color, with refresh modes,
  cleaning, rotation and a simulator for working without the device.
- **Reading:** the built-in reader, [Kore Ink Reader](https://github.com/fifthQuark/koreink-reader), and KOReader, when
  it is installed, for PDF and comics. A default reader setting.
- **Books:** two home pages (Book List and Current Book), a Library with five views, sort and filter, collections, book
  status, and removing with 30 days to undo. Books come from OPDS catalogs, with search and sign-in, or from folders.
- **Dictionaries:** add StarDict dictionaries from a file, or download FreeDict ones by language.
- **Settings:** Wi-Fi, fonts and bold, size of everything, dark mode, front light and warmth, sleep, cover and low
  battery, page turn buttons, the on-screen keyboard, language, storage, licenses and credits.
- **Languages:** English and Hebrew complete, with the whole layout mirrored for right-to-left.
- **First start:** language, Wi-Fi, catalogs, reading comfort and a tour, each with Skip.

## How it works

Kore Ink is a few programs that talk through a control socket: the compositor (`crates/koreink`), the shell
(`crates/koreink-shell`), and apps, readers and plugins, each a program of its own. `docs/01-architecture.md` is the
whole picture; `crates/koreink-shell/README.md` is a map of the shell, file by file, with where it keeps things and how
a few things happen; `docs/21-writing-plugins.md` is for people who write plugins.

## Installing

Version 1 ships as `.deb` and `.apk` packages for an existing Debian or Alpine system: `koreink`, `koreink-shell` and,
for devices that run `epdd`, `koreink-adapter-epdd`. They are built from this repository with the distribution's own
Rust; `packaging/README.md` has the commands. A login manager then lists a **Kore Ink** session, or run
`koreink-session` from a text console. The reader is built from its own repository.

No ready-made packages are published yet, and none for 64-bit ARM: build them on the device, as `docs/plans/m5.md`
describes for the Boox.

## Building

Kore Ink is built and tested in Debian 14 and Alpine 3.24 containers, the same ones CI uses:

    scripts/ci.sh debian          # format, clippy, tests and repository checks in Debian
    scripts/ci.sh alpine          # the same in Alpine
    scripts/ci.sh debian cargo build --workspace

Needs `podman`. On a system with the libraries in `ci/Containerfile.debian` or `ci/Containerfile.alpine` installed,
plain `scripts/check.sh`, `cargo build --workspace` and `cargo test --workspace` work too. CI on GitHub runs only when
started by hand. To try the shell without a device, `scripts/run-sim.sh mono16` (or `cfa` for a color panel) opens the
compositor in a desktop window.

## Contributing

Read `CLAUDE.md` and `docs/` first. Text for people goes in `locales/en/koreink.ftl` (and its Hebrew translation in `locales/he/`), never in code;
`cargo xtask check` enforces this.

AI tools, including Claude Code, were used to write much of this project.

## License

Licensed under either of

- Apache License, Version 2.0 (`LICENSE-APACHE` or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license (`LICENSE-MIT` or <https://opensource.org/licenses/MIT>)

at your option.

The license does not cover the name. "Kore Ink" stays with the project; forks should use another name.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Kore Ink
by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional
terms or conditions.
