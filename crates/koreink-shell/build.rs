// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pack the Phosphor icons in `icons/` into a GResource (docs/10, "Icons"), so they ship inside
//! the program and take the text color as symbolic icons. Names get a `ki-` prefix so they never
//! clash with an installed icon theme.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let dir =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default()).join("icons");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    println!("cargo::rerun-if-changed=icons"); // text-check: not for people
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|r| {
            r.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with("-symbolic.svg"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gresources>\n  <gresource prefix=\"/org/koreink/shell/icons/scalable/actions\">\n",
    );
    for n in &names {
        let _ = writeln!(xml, "    <file alias=\"ki-{n}\">{n}</file>"); // text-check: not for people
    }
    xml.push_str("  </gresource>\n</gresources>\n");
    let xml_path = out.join("icons.gresource.xml");
    if let Err(e) = std::fs::write(&xml_path, xml) {
        println!("cargo::error=cannot write {}: {e}", xml_path.display()); // text-check: not for people
        return;
    }
    let target = out.join("icons.gresource");
    let status = Command::new("glib-compile-resources")
        .arg(format!("--sourcedir={}", dir.display())) // text-check: not for people
        .arg(format!("--target={}", target.display())) // text-check: not for people
        .arg(&xml_path)
        .status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => println!("cargo::error=glib-compile-resources failed: {s}"), // text-check: not for people
        Err(e) => println!("cargo::error=glib-compile-resources not found: {e}"), // text-check: not for people
    }
}
