// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the settings portal tells apps (docs/26, "Settings: what apps are told"): light or dark,
//! contrast, no animation, the accent, Kore Ink's fonts and text size, and whether color is on.
//! Worked out here from the shell's own settings, so the values are the same on every call.

use std::collections::BTreeMap;

use gtk4::glib::{self, Variant, prelude::ToVariant};

/// The freedesktop namespace every toolkit reads.
pub const APPEARANCE: &str = "org.freedesktop.appearance";
/// GNOME's interface settings, read by GTK and by older apps.
pub const INTERFACE: &str = "org.gnome.desktop.interface";
/// Kore Ink's own (docs/08): whether color is on.
pub const DISPLAY: &str = "org.koreink.display";

/// The size GTK takes a font in, before `text-scaling-factor`.
const FONT_POINTS: u32 = 11;

/// What the shell knows that apps are told.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Dark mode.
    pub dark: bool,
    /// The panel shows no color at all.
    pub mono_panel: bool,
    /// Color is on (a color panel with color not turned off).
    pub color_on: bool,
    /// The theme's accent, 0 to 255 each.
    pub accent: [u8; 3],
    /// Kore Ink's font.
    pub ui_font: String,
    /// The book font, when "Offer this font to readers" is on.
    pub book_font: Option<String>,
    /// Kore Ink's text size compared with Normal.
    pub text_factor: f64,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            dark: false,
            mono_panel: true,
            color_on: false,
            accent: [0, 0, 0],
            ui_font: "Atkinson Hyperlegible".to_owned(), // text-check: not for people (a font family)
            book_font: None,
            text_factor: 1.0,
        }
    }
}

/// A value for one key.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `u`.
    U32(u32),
    /// `b`.
    Bool(bool),
    /// `d`.
    F64(f64),
    /// `s`.
    Str(String),
    /// `(ddd)`, a color from 0 to 1.
    Rgb([f64; 3]),
}

impl Value {
    /// As D-Bus sends it.
    pub fn variant(&self) -> Variant {
        match self {
            Value::U32(v) => v.to_variant(),
            Value::Bool(v) => v.to_variant(),
            Value::F64(v) => v.to_variant(),
            Value::Str(v) => v.to_variant(),
            Value::Rgb([r, g, b]) => (*r, *g, *b).to_variant(),
        }
    }
}

/// Every namespace, key and value, in a fixed order.
pub fn values(l: &Look) -> BTreeMap<(&'static str, &'static str), Value> {
    let mut m = BTreeMap::new();
    // 1 prefers dark, 2 prefers light (the portal's own numbers).
    m.insert(("color-scheme", APPEARANCE), Value::U32(if l.dark { 1 } else { 2 }));
    // High contrast where the panel has no color: apps then draw clear lines and no faint grays.
    m.insert(("contrast", APPEARANCE), Value::U32(u32::from(l.mono_panel)));
    m.insert(("reduced-motion", APPEARANCE), Value::U32(1));
    let accent = if l.color_on {
        l.accent
    } else {
        let [r, g, b] = l.accent;
        let y = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
        let y = u8::try_from(y).unwrap_or(0);
        [y, y, y]
    };
    m.insert(
        ("accent-color", APPEARANCE),
        Value::Rgb(accent.map(|c| f64::from(c) / 255.0)),
    );
    m.insert(
        ("color-scheme", INTERFACE),
        Value::Str(if l.dark { "prefer-dark" } else { "default" }.to_owned()), // text-check: not for people (GSettings values)
    );
    m.insert(
        ("font-name", INTERFACE),
        Value::Str(format!("{} {FONT_POINTS}", l.ui_font)), // text-check: not for people (a font description)
    );
    if let Some(book) = &l.book_font {
        m.insert(
            ("document-font-name", INTERFACE),
            Value::Str(format!("{book} {FONT_POINTS}")), // text-check: not for people (a font description)
        );
    }
    m.insert(
        ("text-scaling-factor", INTERFACE),
        Value::F64((l.text_factor * 100.0).round() / 100.0),
    );
    // GTK reads these three as its own animation, cursor and scroll bar settings.
    m.insert(("enable-animations", INTERFACE), Value::Bool(false));
    m.insert(("cursor-blink", INTERFACE), Value::Bool(false));
    // Scroll bars that stay, rather than fade in and out.
    m.insert(("overlay-scrolling", INTERFACE), Value::Bool(false));
    m.insert(("color", DISPLAY), Value::Bool(l.color_on));
    m
}

/// True when `namespace` is asked for by `patterns`: empty means all, and a pattern may end in
/// `*`, as the portal's ReadAll allows.
pub fn asked(patterns: &[String], namespace: &str) -> bool {
    patterns.is_empty()
        || patterns.iter().any(|p| match p.strip_suffix('*') {
            Some(prefix) => namespace.starts_with(prefix),
            None => p == namespace,
        })
}

/// ReadAll's answer: `a{sa{sv}}` for the namespaces asked for.
pub fn read_all(l: &Look, patterns: &[String]) -> Variant {
    let mut by_ns: BTreeMap<&str, BTreeMap<&str, Variant>> = BTreeMap::new();
    for ((key, ns), v) in values(l) {
        if asked(patterns, ns) {
            by_ns.entry(ns).or_default().insert(key, v.variant());
        }
    }
    let entries: Vec<Variant> = by_ns
        .into_iter()
        .map(|(ns, keys)| {
            let inner = glib::VariantDict::new(None);
            for (k, v) in keys {
                inner.insert_value(k, &v);
            }
            glib::Variant::from_dict_entry(&ns.to_variant(), &inner.end())
        })
        .collect();
    Variant::array_from_iter_with_type(
        glib::VariantTy::new("{sa{sv}}").unwrap_or(glib::VariantTy::VARIANT),
        entries,
    )
}

/// Read's answer for one key, if Kore Ink has it.
pub fn read(l: &Look, namespace: &str, key: &str) -> Option<Variant> {
    values(l)
        .into_iter()
        .find(|((k, ns), _)| *k == key && *ns == namespace)
        .map(|(_, v)| v.variant())
}

/// The keys whose values differ between `old` and `new`, with the new value.
pub fn changes(old: &Look, new: &Look) -> Vec<(&'static str, &'static str, Value)> {
    let before = values(old);
    values(new)
        .into_iter()
        .filter(|(k, v)| before.get(k) != Some(v))
        .map(|((key, ns), v)| (ns, key, v))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn dark_mode_and_the_rest_reach_apps() {
        let l = Look {
            dark: true,
            book_font: Some("Literata".into()),
            text_factor: 1.15,
            ..Look::default()
        };
        assert_eq!(read(&l, APPEARANCE, "color-scheme").unwrap().get::<u32>(), Some(1));
        assert_eq!(read(&l, APPEARANCE, "reduced-motion").unwrap().get::<u32>(), Some(1));
        assert_eq!(read(&l, APPEARANCE, "contrast").unwrap().get::<u32>(), Some(1));
        assert_eq!(
            read(&l, INTERFACE, "font-name").unwrap().get::<String>().as_deref(),
            Some("Atkinson Hyperlegible 11")
        );
        assert_eq!(
            read(&l, INTERFACE, "document-font-name").unwrap().get::<String>().as_deref(),
            Some("Literata 11")
        );
        assert_eq!(read(&l, INTERFACE, "enable-animations").unwrap().get::<bool>(), Some(false));
        assert_eq!(read(&l, INTERFACE, "text-scaling-factor").unwrap().get::<f64>(), Some(1.15));
        assert!(read(&l, INTERFACE, "nothing").is_none());
        let light = Look::default();
        assert_eq!(read(&light, APPEARANCE, "color-scheme").unwrap().get::<u32>(), Some(2));
        assert!(read(&light, INTERFACE, "document-font-name").is_none());
    }

    #[test]
    fn the_accent_is_gray_without_color() {
        let mut l = Look { accent: [255, 0, 0], ..Look::default() };
        let gray = read(&l, APPEARANCE, "accent-color").unwrap().get::<(f64, f64, f64)>().unwrap();
        assert!((gray.0 - gray.1).abs() < 1e-9 && (gray.1 - gray.2).abs() < 1e-9);
        l.color_on = true;
        l.mono_panel = false;
        let red = read(&l, APPEARANCE, "accent-color").unwrap().get::<(f64, f64, f64)>().unwrap();
        assert_eq!(red, (1.0, 0.0, 0.0));
        assert_eq!(read(&l, APPEARANCE, "contrast").unwrap().get::<u32>(), Some(0));
        assert_eq!(read(&l, DISPLAY, "color").unwrap().get::<bool>(), Some(true));
    }

    #[test]
    fn read_all_takes_patterns() {
        let l = Look::default();
        let all = read_all(&l, &[]);
        assert_eq!(all.type_().as_str(), "a{sa{sv}}");
        assert_eq!(all.n_children(), 3);
        let some = read_all(&l, &["org.freedesktop.*".into()]);
        assert_eq!(some.n_children(), 1);
        let none = read_all(&l, &["org.kde.kdeglobals".into()]);
        assert_eq!(none.n_children(), 0);
    }

    #[test]
    fn only_what_changed_is_told() {
        let a = Look::default();
        let b = Look { dark: true, ..Look::default() };
        let c: Vec<_> = changes(&a, &b).into_iter().map(|(ns, k, _)| (ns, k)).collect();
        assert_eq!(c, [(APPEARANCE, "color-scheme"), (INTERFACE, "color-scheme")]);
        assert!(changes(&a, &a).is_empty());
    }
}
