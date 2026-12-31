// SPDX-License-Identifier: MIT OR Apache-2.0
//! The sample page for the owner (docs/05, M4): every component on the six templates, with the
//! content of the matching design pictures. Books, names and numbers are samples.

use gtk4::prelude::*;
use koreink_text::tr;

use crate::theme::Control;
use crate::ui::{Choice, Footer, Group, Tile, Ui};

/// The six sample pages, by template, with the design picture each is compared with.
pub const PAGES: [(&str, &str); 6] = [
    ("list", "Settings"),
    ("panel", "QuickSettings"),
    ("grid", "Apps"),
    ("detail", "BookDetails"),
    ("choice", "DefaultReader"),
    ("message", "LowBattery"),
];

pub(crate) const TIME: &str = "10:42";
pub(crate) const BATTERY: u8 = 78;
pub(crate) const ICONS: [&str; 4] = ["airplane", "bluetooth", "wifi-high", "sun"];

/// Build the sample page `name` for a screen `width` pixels wide, or `None` for an unknown name.
pub fn page(ui: &Ui, name: &str, width: i32) -> Option<gtk4::Widget> {
    let bar = ui.bar(Some(TIME), &ICONS, Some(BATTERY), false);
    let t = &ui.text;
    let w: gtk4::Widget = match name {
        "list" => ui
            .frame(
                Some(&bar),
                &ui.home_tabs(4, width - 2 * ui.tokens.margin as i32),
                &list(ui),
                Some(Footer { page: 1, pages: 3 }),
            )
            .upcast(),
        "panel" => {
            let below = ui.frame(
                Some(&bar),
                &ui.home_tabs(0, width - 2 * ui.tokens.margin as i32),
                &books(ui, width),
                Some(Footer { page: 1, pages: 2 }),
            );
            let sheet = quick_settings(ui, width);
            let top = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            top.append(&ui.bar(Some(TIME), &ICONS, Some(BATTERY), true));
            sheet.add_css_class("ki-page");
            top.append(&sheet);
            ui.panel(&top, &below).upcast()
        }
        "grid" => {
            let body = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
            body.append(&ui.heading(&tr!(t, "sample-all-apps")));
            body.append(&apps(ui, width));
            ui.frame(
                Some(&bar),
                &ui.home_tabs(3, width - 2 * ui.tokens.margin as i32),
                &body,
                Some(Footer { page: 1, pages: 2 }),
            )
            .upcast()
        }
        "detail" => ui
            .frame(
                Some(&bar),
                &ui.title_row(&tr!(t, "sample-book-details")),
                &detail(ui),
                None,
            )
            .upcast(),
        "choice" => ui
            .frame(
                Some(&bar),
                &ui.title_row(&tr!(t, "sample-default-reader")),
                &choice(ui),
                None,
            )
            .upcast(),
        "message" => ui
            .frame(
                Some(&bar),
                &ui.title_row(&tr!(t, "sample-collections")),
                &message(ui),
                None,
            )
            .upcast(),
        _ => return None,
    };
    // For scripts/check-labels.sh: proves the check fails on a control without a name.
    if std::env::var_os("KOREINK_SAMPLE_UNNAMED").is_some() {
        if let Some(b) = w.downcast_ref::<gtk4::Box>() {
            b.append(&gtk4::Button::new());
        } else if let Some(o) = w.downcast_ref::<gtk4::Overlay>() {
            o.add_overlay(&gtk4::Button::new());
        }
    }
    Some(w)
}

fn list(ui: &Ui) -> gtk4::Box {
    let t = &ui.text;
    ui.list(vec![
        Group {
            heading: Some(tr!(t, "sample-group-home")),
            rows: vec![
                ui.row(
                    &tr!(t, "sample-row-home-page"),
                    &tr!(t, "sample-value-book-list"),
                    true,
                )
                .upcast(),
                ui.row(
                    &tr!(t, "sample-default-reader"),
                    &tr!(t, "sample-reader-built-in"),
                    true,
                )
                .upcast(),
                ui.row(
                    &tr!(t, "sample-row-book-folders"),
                    &tr!(t, "sample-value-folders", count = 1),
                    true,
                )
                .upcast(),
            ],
        },
        Group {
            heading: Some(tr!(t, "sample-group-screen")),
            rows: vec![
                ui.slider_row("sun", &tr!(t, "shell-front-light"), 42)
                    .upcast(),
                ui.slider_row("sun-horizon", &tr!(t, "shell-warmth"), 18)
                    .upcast(),
                ui.row(
                    &tr!(t, "sample-row-screen-modes"),
                    &tr!(t, "sample-value-modes"),
                    true,
                )
                .upcast(),
                ui.stepper_row(
                    &tr!(t, "sample-row-clean-every"),
                    &tr!(t, "sample-value-pages", count = 6),
                )
                .upcast(),
                ui.switch_row(&tr!(t, "shell-tile-dark"), false).upcast(),
            ],
        },
    ])
}

pub(crate) fn quick_settings(ui: &Ui, width: i32) -> gtk4::Box {
    let t = &ui.text;
    let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
    let tiles = gtk4::Grid::new();
    let gap = ui.tokens.gap;
    tiles.set_row_spacing(gap);
    tiles.set_column_spacing(gap);
    tiles.set_column_homogeneous(true);
    let columns = if width < 500 { 2 } else { 3 };
    let all = [
        (Control::Wifi, true),
        (Control::Bluetooth, true),
        (Control::Airplane, false),
        (Control::Color, true),
        (Control::Dark, false),
        (Control::Fast, false),
    ];
    for (i, (control, on)) in all.into_iter().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        tiles.attach(
            &ui.tile(Tile { control, on }),
            i % columns,
            i / columns,
            1,
            1,
        );
    }
    col.append(&tiles);
    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    actions.set_homogeneous(true);
    for (icon, id) in [
        ("broom", tr!(t, "sample-action-clean")),
        ("device-rotate", tr!(t, "sample-action-rotate")),
        ("moon", tr!(t, "sample-action-sleep")),
        ("device-tablet", tr!(t, "sample-action-screen")),
    ] {
        actions.append(&ui.action(icon, &id));
    }
    col.append(&actions);
    col.append(&ui.list(vec![Group {
        heading: None,
        rows: vec![
            ui.slider_row("sun", &tr!(t, "shell-front-light"), 42).upcast(),
            ui.slider_row("sun-horizon", &tr!(t, "shell-warmth"), 18).upcast(),
        ],
    }]));
    col
}

pub(crate) fn books(ui: &Ui, width: i32) -> gtk4::Grid {
    let t = &ui.text;
    let titles = [
        tr!(t, "sample-book-1"),
        tr!(t, "sample-book-2"),
        tr!(t, "sample-book-3"),
        tr!(t, "sample-book-4"),
        tr!(t, "sample-book-title"),
        tr!(t, "sample-book-6"),
        tr!(t, "sample-book-7"),
        tr!(t, "sample-book-8"),
    ];
    let authors = [tr!(t, "sample-author-1"), tr!(t, "sample-book-author")];
    let width = width - 2 * ui.tokens.margin as i32;
    let (_, cell) = ui.grid_cell(width);
    let tiles = titles
        .iter()
        .zip(authors.iter().cycle())
        .map(|(title, author)| ui.cover_tile(title, author, true, cell).upcast())
        .collect();
    ui.grid(tiles, width)
}

fn apps(ui: &Ui, width: i32) -> gtk4::Grid {
    let t = &ui.text;
    let installing = tr!(t, "sample-installing", percent = 40);
    let list = [
        ("globe", tr!(t, "sample-app-browser"), None),
        ("book-open", tr!(t, "sample-app-koreader"), None),
        ("books", tr!(t, "sample-app-dictionary"), None),
        ("hard-drives", tr!(t, "sample-app-files"), None),
        ("chart-bar", tr!(t, "sample-app-stats"), None),
        ("palette", tr!(t, "sample-app-drawing"), None),
        ("magnifying-glass", tr!(t, "sample-app-search"), None),
        (
            "cloud",
            tr!(t, "sample-app-weather"),
            Some(installing.as_str()),
        ),
    ];
    let tiles = list
        .iter()
        .map(|(icon, name, caption)| ui.app_tile(icon, name, *caption).upcast())
        .collect();
    ui.grid(tiles, width - 2 * ui.tokens.margin as i32)
}

fn detail(ui: &Ui) -> gtk4::Box {
    let t = &ui.text;
    let title = tr!(t, "sample-book-title");
    let cover = ui.cover_tile(&title, &tr!(t, "sample-book-author"), false, ui.px(40.0));
    let facts = [
        tr!(t, "sample-book-author"),
        tr!(t, "sample-book-file"),
        tr!(t, "sample-book-added"),
    ];
    let actions = [
        ui.button(&tr!(t, "sample-read"), true),
        ui.button(&tr!(t, "sample-open-with"), false),
    ];
    let rows = Group {
        heading: None,
        rows: vec![
            ui.row(
                &tr!(t, "sample-row-series"),
                &tr!(t, "sample-value-series"),
                true,
            )
            .upcast(),
            ui.row(
                &tr!(t, "sample-collections"),
                &tr!(t, "sample-value-collections"),
                true,
            )
            .upcast(),
            ui.row(
                &tr!(t, "sample-row-status"),
                &tr!(t, "sample-value-finished"),
                true,
            )
            .upcast(),
        ],
    };
    let remove = ui.button(&tr!(t, "sample-remove"), false);
    ui.detail(&cover, &title, &facts, &actions, rows, Some(&remove))
}

fn choice(ui: &Ui) -> gtk4::Box {
    let t = &ui.text;
    let formats = [
        tr!(t, "sample-format-epub"),
        tr!(t, "sample-format-pdf"),
        tr!(t, "sample-format-comics"),
        tr!(t, "sample-format-other"),
    ];
    let segments = ui.segments(&formats, 0);
    let options = [
        Choice {
            name: tr!(t, "sample-reader-built-in"),
            note: tr!(t, "sample-reader-built-in-note"),
        },
        Choice {
            name: tr!(t, "sample-app-koreader"),
            note: tr!(t, "sample-reader-koreader-note"),
        },
        Choice {
            name: tr!(t, "sample-ask-each-time"),
            note: tr!(t, "sample-ask-each-time-note"),
        },
    ];
    let more = ui.button(&tr!(t, "sample-find-readers"), false);
    ui.choice_page(Some(&segments), &options, 0, &[more.upcast()])
}

fn message(ui: &Ui) -> gtk4::Box {
    let t = &ui.text;
    let field = ui.text_field(
        &tr!(t, "sample-collection-name"),
        &tr!(t, "sample-collection-hint"),
    );
    let create = ui.button(&tr!(t, "sample-create"), true);
    let cancel = ui.button(&tr!(t, "sample-cancel"), false);
    ui.message(
        &tr!(t, "sample-new-collection"),
        &tr!(t, "sample-new-collection-words"),
        Some(&field),
        Some(&cancel),
        &create,
    )
}
