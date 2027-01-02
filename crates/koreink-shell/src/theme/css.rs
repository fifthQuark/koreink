// SPDX-License-Identifier: MIT OR Apache-2.0
//! The GTK stylesheet and `theme.json` made from [`Tokens`] (docs/11, "How it is built").
//!
//! Components put these classes on their widgets and use nothing else:
//!
//! | Class | Component (docs/10) |
//! |---|---|
//! | `ki-page` | Page body, with the page margin |
//! | `ki-sleep-page` | The sleep picture's background, with no margin |
//! | `ki-over` | A page laid over another and hiding it, as over the tour's full-size pages |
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
//! | `ki-continue` | Continue Reading on the Book list home page: one wide bordered row |
//! | `ki-home-choice`, `ki-home-card`, `ki-home-card.selected` | A home page or theme to choose in Settings: the button, and the page drawn small in its frame |
//! | `ki-home-card.ki-add` | Add from a File on the Theme page, with a dashed border |
//! | `ki-preview-icon` | An icon on a theme drawn small: black, as on every light tile |
//! | `ki-edit-tile`, `ki-edit-tile.chosen` | A control in the theme editor; the one a color goes to has a thick border |
//! | `ki-swatch` | A color offered in the theme editor, drawn by the component |
//! | `ki-readable` | The theme editor's readability line, in a panel |
//! | `ki-cover` | Cover tile; `ki-cover-art` is the box drawn for a book with no cover, `ki-cover-picture` a book's own cover |
//! | `ki-bar` | Top bar |
//! | `ki-segments`, `ki-segment.selected` | A row of choices, such as file formats |
//! | `ki-switch`, `ki-switch-part.selected` | Switch showing On and Off |
//! | `ki-pin-dot`, `ki-pin-dot.filled` | One typed digit of a PIN, a ring, filled when typed |
//! | `ki-slider` | Front light and warmth sliders |
//! | `ki-stepper` | Minus, value, plus |
//! | `ki-choice`, `ki-choice.chosen` | One option on a Choice page |
//! | `ki-check`, `ki-check.selected`, `ki-check-row` | Square tick box on rows that choose several |
//! | `ki-action` | Quick settings action without a box |
//! | `ki-app`, `ki-app-icon` | App tile and its icon box |
//! | `ki-heading`, `ki-big-title`, `ki-note` | Section heading, a Detail page's title, secondary text |
//! | `ki-sheet` | Quick settings panel over the page |
//! | `ki-bottom-sheet` | Panel rising from the bottom, such as a book's status |
//! | `ki-compact` | Around rows that may be as short as a touch target, so a page fits |
//! | `ki-row.filled` | The chosen row on a panel, filled |
//! | `ki-message` | Message box |
//! | `ki-button.main` | The page's one main action |
//! | `ki-button.ki-key` | A key in the keyboard layout editor: narrower than a touch target, as on the keyboard itself |
//! | `ki-progress`, `ki-progress > .done` | How far through first start |
//! | `ki-stats-numbers`, `ki-stat`, `ki-stat-number` | Numbers side by side in one panel: Reading stats, and the Pen page's values |
//! | `ki-pen-area` | The Pen page's area to draw in |
//! | `ki-chart`, `ki-chart-bars`, `ki-chart-column.selected`, `ki-chart-bar`, `ki-chart-label.selected` | A bar chart: one color, the chosen bar darkest and its label bold |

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
    let heading = if t.bold_headings || t.bold_text {
        700
    } else {
        400
    };
    let weight = if t.bold_text { 700 } else { 400 };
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
    let sleep_pad = t.row_padding;
    let sleep_border = format!("{}px solid {line}", t.border.max(1)); // text-check: not for people (stylesheet)
    // text-check: not for people (stylesheet)
    let _ = write!(
        o,
        "/* Kore Ink theme: {name}. Generated from theme tokens; do not edit. */
* {{ transition: none; animation: none; box-shadow: none; text-shadow: none; outline-style: none; background-image: none; }}
*:focus:focus-visible {{ outline: {focus}px solid {fg}; outline-offset: -{focus}px; }}
.ki-field text:focus-visible {{ outline-style: none; }}
window.koreink, window.koreink .ki-page, window.koreink .ki-sleep-page, window.koreink .ki-over {{ background-color: {bg}; color: {fg}; font-size: {body}px; font-weight: {weight}; {font} }}
window.koreink button, window.koreink entry {{ color: {fg}; font-weight: {weight}; }}
window.koreink.ki-see-through {{ background-color: transparent; }}
.ki-sleep-info {{ background-color: {bg}; border: {sleep_border}; border-radius: {radius}px; padding: {sleep_pad}px; }}
.ki-page {{ padding: 0 {margin}px {margin}px {margin}px; }}
.ki-title-row {{ {title_edge} border-radius: {radius}px; min-height: {touch}px; font-size: {title}px; {title_shade} }}
.ki-title-row > label {{ font-weight: {heading}; }}
.ki-tab {{ min-height: {touch}px; padding: 0 {gap}px; border-radius: 0; background: none; color: {fg}; }}
.ki-tab + .ki-tab {{ border-left: {divider}; }}
.ki-tab.selected {{ font-weight: 700; border-bottom: {underline}px solid {accent}; }}
.ki-button, .ki-icon-button {{ {button_edge} border-radius: {radius}px; min-height: {touch}px; min-width: {touch}px; padding: 0 {gap}px; background-color: {bg}; color: {fg}; box-shadow: {shadow}; {button_shade} }}
.ki-button.main {{ background-color: {fg}; color: {bg}; font-weight: 700; }}
.ki-button.ki-key {{ min-width: 0; padding: 0; }}
.ki-button.accent {{ background-color: {accent}; color: {on_accent}; font-weight: 700; }}
.ki-group-heading {{ font-weight: {heading}; margin-bottom: {gap}px; }}
.ki-group {{ {rows_edge} border-radius: {radius}px; margin-bottom: {group_gap}px; {panel_shade} }}
.ki-row {{ {row_edge} min-height: {row}px; padding: 0 {row_padding}px; }}
.ki-group > .ki-row + .ki-row {{ border-top: {divider}; }}
.ki-group > .ki-row {{ border-radius: 0; }}
.ki-group > .ki-row:first-child {{ border-top-left-radius: {inner_radius}px; border-top-right-radius: {inner_radius}px; }}
.ki-group > .ki-row:last-child {{ border-bottom-left-radius: {inner_radius}px; border-bottom-right-radius: {inner_radius}px; }}
.ki-row > .ki-segments, .ki-row > .ki-switch {{ margin-top: {inset}px; margin-bottom: {inset}px; }}
.ki-row.selected {{ font-weight: 700; {selected_shade} }}
.ki-tile {{ {tile_edge} border-radius: {radius}px; min-height: {tile}px; padding: 0 {row_padding}px; background-color: {bg}; color: {fg}; }}
.ki-tile.on .ki-tile-name {{ font-weight: 700; }}
.ki-switch {{ {button_edge} border-radius: {radius}px; min-height: {touch}px; min-width: {switch}px; }}
.ki-field {{ border: {border}px solid {line}; border-radius: {radius}px; min-height: {touch}px; padding: 0 {gap}px; background-color: {bg}; color: {fg}; }}
.ki-field > image {{ -gtk-icon-size: {knob}px; min-width: {touch}px; min-height: {touch}px; color: {fg}; opacity: 1; }}
.ki-footer {{ min-height: {touch}px; border-top: {border}px solid {line}; }}
.ki-footer button.next {{ font-weight: 700; }}
.ki-caption {{ font-size: {caption}px; }}
.ki-cover-art {{ border: {border}px solid {line}; border-radius: {radius}px; padding: {gap}px; background-color: {bg}; }}
.ki-cover-picture {{ border: {border}px solid {line}; border-radius: {radius}px; }}
.ki-cover-small {{ padding: 0; }}
.ki-continue {{ {rows_edge} border-radius: {radius}px; padding: 0; background: none; color: {fg}; }}
.ki-home-choice {{ background: none; border: none; padding: 0; color: {fg}; }}
.ki-home-card {{ border: {border}px solid {line}; border-radius: {radius}px; padding: {gap}px; margin: {border}px; background: none; color: {fg}; }}
.ki-home-card.selected {{ border: {underline}px solid {accent}; margin: 0; }}
.ki-home-card.ki-add {{ border-style: dashed; }}
.ki-preview-icon {{ color: {black}; }}
.ki-tile.ki-edit-tile {{ min-height: {edit_tile}px; }}
.ki-tile.on.ki-edit-tile .ki-tile-name {{ font-weight: 400; }}
.ki-tile.ki-edit-tile.chosen {{ border: {underline}px solid {accent}; }}
.ki-tile.on.ki-edit-tile.chosen .ki-tile-name {{ font-weight: 700; }}
.ki-swatch {{ background: none; border: none; padding: 0; min-height: {touch}px; min-width: 0; }}
.ki-readable {{ padding: {row_padding}px; }}
.ki-bar {{ min-height: {touch}px; padding: 0 {margin}px; background-color: {bg}; color: {fg}; border: none; border-radius: 0; }}
.ki-segments {{ border: {border}px solid {line}; border-radius: {radius}px; }}
.ki-segment {{ min-height: {touch}px; border: none; border-radius: 0; background: none; color: {fg}; }}
.ki-segment + .ki-segment {{ border-left: {border}px solid {line}; }}
.ki-segment.selected {{ background-color: {fg}; color: {bg}; font-weight: 700; }}
.ki-switch {{ padding: 0; background: none; }}
.ki-switch-part {{ padding: 0 {gap}px; min-height: {touch}px; }}
.ki-pin-dot {{ min-width: {pin_dot}px; min-height: {pin_dot}px; border: {border}px solid {fg}; border-radius: 50%; background: none; }}
.ki-pin-dot.filled {{ background-color: {fg}; }}
.ki-switch-part.selected {{ background-color: {fg}; color: {bg}; font-weight: 700; }}
.ki-slider trough {{ min-height: {slider_line}px; background-color: {fg}; box-shadow: inset 0 {slider_cover}px {bg}, inset 0 -{slider_cover}px {bg}; border: none; border-radius: 0; }}
.ki-slider highlight {{ min-height: {slider_line}px; margin: 0; background-color: {fg}; border: none; border-radius: 0; }}
.ki-slider slider {{ min-width: {knob}px; min-height: {knob}px; margin: -{knob_margin}px 0; border: {border}px solid {fg}; border-radius: 50%; background-color: {bg}; }}
.ki-stepper > button {{ min-width: {touch}px; }}
.ki-choice {{ min-height: {row}px; padding: 0 {row_padding}px; background: none; border-radius: 0; color: {fg}; }}
.ki-compact > .ki-choice, .ki-compact > .ki-row {{ min-height: {touch}px; }}
.ki-row.filled {{ background-color: {fg}; color: {bg}; font-weight: 700; }}
.ki-bottom-sheet {{ background-color: {bg}; border-top: {sheet_line}px solid {line}; border-radius: {big_radius}px {big_radius}px 0 0; padding: {margin}px; }}
.ki-choice > radio, .ki-choice > check {{ -gtk-icon-source: none; min-width: 0; min-height: 0; margin: 0; padding: 0; border: none; background: none; }}
.ki-choice.chosen .ki-choice-name {{ font-weight: 700; }}
.ki-action {{ min-height: {touch}px; padding: 0 {gap}px; border: none; background: none; color: {fg}; }}
.ki-app {{ background: none; border: none; padding: 0; color: {fg}; }}
.ki-app-icon {{ border: {border}px solid {line}; border-radius: {radius}px; min-width: {app}px; min-height: {app}px; background-color: {bg}; }}
.ki-heading {{ font-size: {body}px; font-weight: {heading}; }}
.ki-big-title {{ font-size: {big}px; font-weight: 700; }}
.ki-note {{ font-size: {caption}px; }}
.ki-sheet {{ background-color: {bg}; border-bottom: {sheet_line}px solid {line}; }}
.ki-message {{ border: {sheet_line}px solid {line}; border-radius: {big_radius}px; padding: {margin}px; background-color: {bg}; box-shadow: {shadow}; }}
.ki-message-title {{ font-size: {title}px; font-weight: 700; }}
.ki-code-box {{ border: {border}px solid {fg}; border-radius: {radius}px; min-width: {radio}px; padding: {gap}px; font-size: {title}px; font-weight: 700; }}
.ki-battery-badge {{ border: {border}px solid {fg}; border-radius: {border}px; padding: 0 {border}px; min-width: 3ch; font-size: smaller; font-weight: 700; }}
.ki-battery-tip {{ background-color: {fg}; min-width: {border}px; min-height: 6px; border-radius: 0 {border}px {border}px 0; }}
.ki-bubble {{ border: {border}px solid {fg}; border-radius: {radius}px; padding: {gap}px; }}
.ki-bubble-mine {{ background-color: {fg}; color: {bg}; }}
.ki-bubble-time {{ font-size: smaller; }}
.ki-unread {{ font-weight: 700; }}
.ki-here {{ padding: {gap}px; }}
.ki-here-big {{ font-size: 96px; font-weight: 700; }}
window.koreink .ki-here.ki-here-dark, window.koreink .ki-here.ki-here-dark label {{ background-color: {fg}; color: {bg}; }}
.ki-tablet-area {{ border: {sheet_line}px dashed {line}; background-color: {bg}; }}
.ki-tablet-label {{ background-color: {bg}; padding: {gap}px; margin: {margin}px; border-radius: {radius}px; }}
.ki-radio {{ min-width: {radio}px; min-height: {radio}px; border: {border}px solid {fg}; border-radius: 50%; background-color: {bg}; }}
.ki-radio.selected {{ background-color: {fg}; box-shadow: inset 0 0 0 {radio_ring}px {bg}; }}
.ki-check {{ min-width: {radio}px; min-height: {radio}px; border: {border}px solid {fg}; border-radius: {radius}px; background-color: {bg}; }}
.ki-check.selected {{ background-color: {fg}; color: {bg}; }}
.ki-check-row, .ki-check-row:checked {{ background-color: {bg}; color: {fg}; }}
.ki-progress {{ border: {border}px solid {line}; border-radius: {gap}px; min-height: {gap}px; }}
.ki-progress > .done {{ background-color: {fg}; }}
.ki-stat {{ padding: {gap}px; }}
.ki-group.ki-stats-numbers, .ki-group.ki-chart, .ki-group.ki-pen-area {{ margin-bottom: 0; }}
.ki-stat + .ki-stat {{ border-left: {divider}; }}
.ki-stat-number {{ font-size: {title}px; font-weight: 700; }}
.ki-chart {{ padding: {row_padding}px; }}
.ki-chart-bars {{ border-bottom: {border}px solid {line}; }}
.ki-chart-column {{ background: none; border: none; border-radius: 0; padding: 0; min-height: 0; min-width: 0; }}
.ki-chart-bar {{ background-color: {mid}; border-radius: {radius}px {radius}px 0 0; }}
.ki-chart-column.selected .ki-chart-bar {{ background-color: {fg}; }}
.ki-chart-label.selected {{ font-weight: 700; }}
",
        name = t.name.replace("*/", ""),
        black = Rgb::BLACK.hex(),
        mid = mid(c.text, c.background),
        focus = t.border,
        inner_radius = radius.saturating_sub(t.border),
        inset = (t.gap / 2).max(2),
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
        pin_dot = (t.touch * 2 / 5).max(8),
        edit_tile = t.touch * 3 / 2,
        switch = t.touch * 2,
        underline = t.border * 2,
        border = t.border,
        slider_line = t.border * 3,
        slider_cover = (t.border * 3).saturating_sub(t.divider) / 2,
        knob = t.touch / 2,
        knob_margin = t.touch / 4,
        app = t.touch * 2,
        big = t.text_title * 3 / 2,
        sheet_line = t.border * 2,
        big_radius = t.corner * 2,
        radio = t.touch / 2,
        radio_ring = t.touch / 10,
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

/// Halfway between two colors, for the bars of a chart that are not chosen (docs/10: one color,
/// the chosen bar darkest).
fn mid(a: Rgb, b: Rgb) -> String {
    let m = |i: usize| -> u8 {
        let (x, y) = (
            a.0.get(i).copied().unwrap_or(0),
            b.0.get(i).copied().unwrap_or(0),
        );
        u8::try_from((u16::from(x) + u16::from(y)) / 2).unwrap_or(128)
    };
    Rgb([m(0), m(1), m(2)]).hex()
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
        "bold_text": t.bold_text,
        "reading_font": t.reading_font,
        "reading_bold": t.reading_bold,
        "icons": t.icons,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}
