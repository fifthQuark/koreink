# 14 Licensing

Kore Ink is licensed under **MIT OR Apache-2.0**, at the user's choice. This is the usual pair for Rust
projects: MIT is short and widely accepted, and Apache 2.0 adds a patent grant. Full texts are in
`LICENSE-MIT` and `LICENSE-APACHE`. This document gives rules for the project, not legal advice.

## In the repository

- Every crate: `license = "MIT OR Apache-2.0"` in `Cargo.toml`, inherited from the workspace.
- Every source file starts with `// SPDX-License-Identifier: MIT OR Apache-2.0`.
- README, at the end: "Unless you explicitly state otherwise, any contribution intentionally submitted for
  inclusion in Kore Ink by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
  without any additional terms or conditions."
- The code license does not cover the name. "Kore Ink" stays with the project; forks should rename.

## What may be built in

Anything linked into `koreink`, `koreink-shell` or `inkmap`, or into the bundled plugins:

| License | Allowed? |
|---|---|
| MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CC0-1.0, Unlicense | Yes, keep notices |
| MPL-2.0 (`cssparser`, `dtoa-short`, through the HTML cleaner) | Yes. Publish changes to those files |
| LGPL system libraries (GTK, libudev) | Yes, as ordinary shared libraries. Never static |
| SIL Open Font License 1.1 (fonts, as separate packages) | Yes. Fonts are never linked into the code |
| GPL or AGPL, any version | **No.** It would change the license of the whole program |
| No license, or unclear | **No** |

Enforce it with `cargo deny check licenses` in CI:

```toml
[licenses]
allow = ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "ISC",
         "Zlib", "Unicode-3.0", "CC0-1.0", "Unlicense", "MPL-2.0", "CDLA-Permissive-2.0"]
```

A license not on this list needs the owner's decision, not a quiet addition.

## Copied code

Do not copy or closely translate code from GPL or AGPL projects into this repository. That includes
KOReader, CREngine, Blaze, FBInk and PineNote tools. Reading them to learn how a device behaves is fine:
write down the facts, then write new code. Code from MIT or Apache projects may be copied with its notice,
listed in `THIRD-PARTY.md`.

## Separate programs keep their own licenses

| Program | License | Rule |
|---|---|---|
| `koreink-reader` | Own code MIT OR Apache-2.0, engine GPL, KOReader's LunaSVG patches AGPL 3, finished program AGPL 3 (D84) | Its own repository. Nothing from it is copied into Kore Ink |
| KOReader | AGPL 3 | Run as an app only |
| AppLoad (qtfb), FBInk, KPM | GPL 3 | Do not copy. The bridge in `docs/16` is written from the protocol's facts, as its own package |
| rclone, on-screen keyboards, package services | Various | Run as programs or D-Bus services |
| Third-party plugins and apps | Author's choice | They run as separate programs |

**Adapters** are separate programs, so one may need a different license. A Kindle bridge built on FBInk
would have to be GPL 3. Keep such an adapter in its own repository, with its license stated.

**Shipping an image** that includes `koreink-reader` or KOReader means also meeting their terms: license texts,
notices and access to the matching source. Do this before the first image is published.

## Licenses and credits page

**Settings > About and updates > Licenses and credits.** It thanks the projects Kore Ink stands on, and meets the duty to include their notices. It works offline and without a password, also in Reading mode.

- First Kore Ink itself, then the projects a person sees or uses most, then every other component by name.
- Each row: name, what it is used for, license. Opening it shows version, website, copyright lines and **the full license text**, split into pages.
- **Built automatically, never typed by hand:** Rust crates with `cargo about`, fonts and icons from `THIRD-PARTY.md`, and other installed packages from the system's own license files (`/usr/share/doc/*/copyright` on Debian, the package's license field on Alpine,
  with full texts included by us).
- Separate programs, such as the built-in reader, squeekboard or KOReader, are listed when installed, with their own licenses. For GPL and AGPL programs it also says where to get the matching source code.
- People who contributed to Kore Ink, translators included, are on the same page, from a file in the repository.
- "Save all as a file" writes one text file.
- The build fails if a component has no license text.

## Later changes

A future version can move to a stricter license such as GPL 3. Versions already released stay available
under MIT or Apache 2.0. Relicensing other people's contributions may need care, so decide early.

## AI-written code

Much of this code may be written by Claude Code. In the US, material made purely by AI may have no
copyright, which could limit how far any license can be enforced. A permissive license depends on that
less than a copyleft one. Some projects restrict AI-written code, so check Debian's and Alpine's current
rules before submitting packages there. Say in the README that AI tools were used.
