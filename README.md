# Kore Ink

A reading environment for e-ink: a Linux desktop for e-readers and e-ink tablets, for black-and-white
and color panels. It is a Wayland compositor, a color-mapping library and a touch shell, written in Rust.

Status: early development, milestone M0. Nothing here runs on a device yet. See `docs/05-roadmap.md`
and `docs/20-versions.md`.

## Building

Kore Ink is built and tested in Debian 14 and Alpine 3.24 containers, the same ones CI uses:

    scripts/ci.sh debian          # format, clippy, tests and repository checks in Debian
    scripts/ci.sh alpine          # the same in Alpine
    scripts/ci.sh debian cargo build --workspace

Needs `podman`. On a system with the libraries installed (pixman, xkbcommon, libinput, libudev,
libseat), plain `cargo build --workspace`, `cargo test --workspace` and `cargo xtask check` work too.

## Contributing

Read `CLAUDE.md` and `docs/` first. Text for people goes in `locales/en/koreink.ftl`, never in code;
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
