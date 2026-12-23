// SPDX-License-Identifier: MIT OR Apache-2.0
//! The GTK stylesheet and `theme.json` made from [`Tokens`] (docs/11, "How it is built").
//!
//! Components put these classes on their widgets and use nothing else:
//!
//! | Class | Component (docs/10) |
//! |---|---|
//! | `ki-page` | Page body, with the page margin |
//! | `ki-title-row` | Title row panel: back arrow and title, or the Home tabs |
//! | `ki-tab`, `ki-tab.selected` | Home tabs; the selected one has a thick underline |
//! | `ki-button`, `ki-icon-button` | Buttons |
//! | `ki-group`, `ki-group-heading` | List group panel and its heading |
//! | `ki-row`, `ki-row.selected` | List rows |
//! | `ki-tile`, `ki-tile.on.<control>` | Quick settings tiles |
//! | `ki-switch` | Switch with the word On or Off |
//! | `ki-field` | Text field |
//! | `ki-footer` | Page footer |
//! | `ki-caption` | Small text |
//! | `ki-cover` | Cover tile |

use std::fmt::Write as _;

use super::file::{BorderStyle, Control, Corners, Divider, Rgb, Rows, ShadeKind, Shadow, Sides};
use super::tokens::Tokens;

/// The whole stylesheet.
pub fn css(t: &Tokens) -> String {
    let mut o = String::new();
    let c = t.colors;
    let (bg, fg, accent, on_accent, line) = (
        c.background.hex(),
        c.text.hex(),
        c.accent.hex(),
        c.on_accent.hex(),
        c.border.hex(),
    );
    let font = t
        .font
        .as_deref()
        .map(|f| format!("font-family: \"{f}\";")) // text-check: not for people (stylesheet)
        .unwrap_or_default();
    let heading = if t.bold_headings { 700 } else { 400 };
    let edge = |sides: Sides| border(t, sides, &line);
    let radius = t.corner;
    // Cut corners need a generated border-image (docs/11); until then they are drawn square.
    let radius = if t.corners == Corners::Cut { 0 } else { radius };
    let shadow = match t.shadow {
        Shadow::None => "none".to_owned(),
        Shadow::Hard => format!("{0}px {0}px 0 0 {line}", t.border.max(2) * 2), // text-check: not for people (stylesheet)
    };
    let (shade_bg, shade_fg) = match t.shade {
        Some((fill, text)) => (fill.hex(), text.hex()),
        None => (bg.clone(), fg.clone()),
    };
    let shaded = |on: bool| -> String {
        if on && t.shade.is_some() {
            format!("background-color: {shade_bg}; color: {shade_fg};") // text-check: not for people (stylesheet)
        } else {
            String::new()
        }
    };
    let divider = match t.divider_style {
        Divider::Line => format!("{}px solid {line}", t.divider), // text-check: not for people (stylesheet)
        Divider::Dotted => format!("{}px dotted {line}", t.divider), // text-check: not for people (stylesheet)
        Divider::Space => "none".to_owned(),
    };
    let rows_edge = match t.rows {
        Rows::Panel => edge(t.border_places.panels),
        Rows::Open => "border: none;".to_owned(),
    };
    let sp = t.shade_places;
    // text-check: not for people (stylesheet)
    let _ = write!(
        o,
        "/* Kore Ink theme: {name}. Generated from theme tokens; do not edit. */
* {{ transition: none; animation: none; box-shadow: none; text-shadow: none; outline-style: none; background-image: none; }}
*:focus-visible {{ outline: {focus}px solid {fg}; outline-offset: -{focus}px; }}
window.koreink, window.koreink .ki-page {{ background-color: {bg}; color: {fg}; font-size: {body}px; {font} }}
.ki-page {{ padding: {margin}px; }}
.ki-title-row {{ {title_edge} border-radius: {radius}px; min-height: {touch}px; font-size: {title}px; font-weight: {heading}; {title_shade} }}
.ki-tab {{ min-height: {touch}px; padding: 0 {gap}px; border-radius: 0; background: none; color: {fg}; }}
.ki-tab + .ki-tab {{ border-left: {divider}; }}
.ki-tab.selected {{ font-weight: 700; border-bottom: {underline}px solid {fg}; }}
.ki-button, .ki-icon-button {{ {button_edge} border-radius: {radius}px; min-height: {touch}px; min-width: {touch}px; padding: 0 {gap}px; background-color: {bg}; color: {fg}; box-shadow: {shadow}; {button_shade} }}
.ki-button.suggested {{ background-color: {accent}; color: {on_accent}; font-weight: 700; }}
.ki-group-heading {{ font-size: {caption}px; font-weight: {heading}; margin-top: {group_gap}px; margin-bottom: {gap}px; }}
.ki-group {{ {rows_edge} border-radius: {radius}px; margin-bottom: {group_gap}px; {panel_shade} }}
.ki-row {{ {row_edge} min-height: {row}px; padding: 0 {row_padding}px; }}
.ki-group > .ki-row + .ki-row {{ border-top: {divider}; }}
.ki-row.selected {{ font-weight: 700; {selected_shade} }}
.ki-tile {{ {tile_edge} border-radius: {radius}px; min-height: {tile}px; padding: 0 {row_padding}px; background-color: {bg}; color: {fg}; }}
.ki-tile.on {{ font-weight: 700; }}
.ki-switch {{ {button_edge} border-radius: {radius}px; min-height: {touch}px; min-width: {switch}px; }}
.ki-field {{ border: {border}px solid {line}; border-radius: {radius}px; min-height: {touch}px; padding: 0 {gap}px; background-color: {bg}; color: {fg}; }}
.ki-footer {{ min-height: {touch}px; border-top: {divider}; }}
.ki-caption {{ font-size: {caption}px; }}
.ki-cover {{ border: {divider}; border-radius: {radius}px; min-width: {cover}px; }}
",
        name = t.name.replace("*/", ""),
        focus = t.border,
        body = t.text_body,
        title = t.text_title,
        caption = t.text_caption,
        margin = t.margin,
        gap = t.gap,
        group_gap = t.group_gap,
        touch = t.touch,
        row = t.row,
        row_padding = t.row_padding,
        tile = t.touch * 2,
        switch = t.touch * 2,
        underline = t.border * 2,
        border = t.border,
        cover = t.cover_width,
        title_edge = edge(t.border_places.panels),
        button_edge = edge(t.border_places.buttons),
        row_edge = edge(t.border_places.rows),
        tile_edge = edge(t.border_places.tiles),
        title_shade = shaded(sp.title),
        button_shade = shaded(sp.buttons),
        panel_shade = shaded(sp.panels),
        selected_shade = shaded(sp.selected),
    );
    // Shaded and colored tiles keep black or white text, chosen per panel (docs/10, "Tile").
    for control in Control::ALL {
        if let Some((fill, text)) = t.controls.get(&control) {
            // text-check: not for people (stylesheet)
            let _ = writeln!(
                o,
                ".ki-tile.on.{name} {{ background-color: {fill}; color: {text}; }}",
                name = control.name(),
                fill = fill.hex(),
                text = text.hex(),
            );
        }
    }
    if matches!(
        t.shade_kind,
        ShadeKind::Dots | ShadeKind::Lines | ShadeKind::Hatch
    ) {
        // Patterns are drawn by the components, aligned to the panel, not by the stylesheet.
        o.push_str("/* shading pattern: drawn by components */\n"); // text-check: not for people (stylesheet)
    }
    o
}

fn border(t: &Tokens, sides: Sides, line: &str) -> String {
    let style = match t.border_style {
        BorderStyle::Solid => "solid",
        BorderStyle::Double => "double",
        BorderStyle::Dashed => "dashed",
        BorderStyle::None => return "border: none;".to_owned(),
    };
    // A double border needs at least three pixels to show two lines.
    let width = if t.border_style == BorderStyle::Double {
        t.border.max(3)
    } else {
        t.border
    };
    match sides {
        Sides::All => format!("border: {width}px {style} {line};"), // text-check: not for people (stylesheet)
        Sides::Bottom => format!("border: none; border-bottom: {width}px {style} {line};"), // text-check: not for people (stylesheet)
        Sides::None => "border: none;".to_owned(),
    }
}

/// The tokens as JSON, written to `~/.cache/koreink/theme.json` so the built-in reader can match
/// (docs/11).
pub fn json(t: &Tokens) -> String {
    let hex = |c: Rgb| serde_json::Value::String(c.hex());
    let controls: serde_json::Map<String, serde_json::Value> = t
        .controls
        .iter()
        .map(|(c, (fill, text))| {
            (
                c.name().to_owned(),
                serde_json::json!({ "fill": fill.hex(), "text": text.hex() }),
            )
        })
        .collect();
    let v = serde_json::json!({
        "name": t.name,
        "dark": t.dark,
        "colors": {
            "background": hex(t.colors.background),
            "text": hex(t.colors.text),
            "accent": hex(t.colors.accent),
            "on_accent": hex(t.colors.on_accent),
            "selected": hex(t.colors.selected),
            "border": hex(t.colors.border),
        },
        "controls": controls,
        "shade": t.shade.map(|(fill, text)| serde_json::json!({ "fill": fill.hex(), "text": text.hex() })),
        "shade_kind": t.shade_kind.word(),
        "corners": t.corners.word(),
        "px": {
            "corner": t.corner,
            "border": t.border,
            "divider": t.divider,
            "touch": t.touch,
            "row": t.row,
            "row_padding": t.row_padding,
            "margin": t.margin,
            "gap": t.gap,
            "group_gap": t.group_gap,
            "text_body": t.text_body,
            "text_title": t.text_title,
            "text_caption": t.text_caption,
            "cover_width": t.cover_width,
        },
        "border_style": t.border_style.word(),
        "divider_style": t.divider_style.word(),
        "rows": t.rows.word(),
        "shadow": t.shadow.word(),
        "font": t.font,
        "bold_headings": t.bold_headings,
        "icons": t.icons,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}
