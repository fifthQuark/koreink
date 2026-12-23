// SPDX-License-Identifier: MIT OR Apache-2.0
//! Renderer check for M4 (docs/10, "Toolkit"): open a window styled by Plain's stylesheet, print
//! which GSK renderer GTK chose, and quit after a few seconds. Run under Kore Ink with
//! `GSK_RENDERER=cairo`.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use gtk4::prelude::*;
use koreink_shell::theme;

fn main() -> gtk4::glib::ExitCode {
    let app = gtk4::Application::builder()
        .application_id("org.koreink.RendererCheck")
        .build();
    app.connect_activate(|app| {
        let tokens = theme::tokens(
            &theme::Theme::plain(),
            &theme::Screen {
                px_per_mm: 300.0 / 25.4 / 2.0,
                text_scale: 1.0,
                dark: false,
                mono: true,
                two_levels: false,
            },
            &theme::Monitor,
        );
        let css = gtk4::CssProvider::new();
        css.load_from_string(&theme::css(&tokens));
        gtk4::style_context_add_provider_for_display(
            &gtk4::gdk::Display::default().expect("display"),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        page.add_css_class("ki-page");
        let group = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        group.add_css_class("ki-group");
        for (name, value) in [
            ("Wi-Fi", "Home"),
            ("Text and size", "Normal"),
            ("Dark mode", "Off"),
        ] {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            row.add_css_class("ki-row");
            let label = gtk4::Label::new(Some(name));
            label.set_hexpand(true);
            label.set_xalign(0.0);
            row.append(&label);
            row.append(&gtk4::Label::new(Some(value)));
            group.append(&row);
        }
        page.append(&group);
        let button = gtk4::Button::with_label("Done");
        button.add_css_class("ki-button");
        page.append(&button);
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title("Renderer check")
            .child(&page)
            .build();
        window.add_css_class("koreink");
        window.present();
        let w = window.clone();
        gtk4::glib::timeout_add_seconds_local_once(2, move || {
            let renderer = w.renderer().map(|r| r.type_().name().to_string());
            println!("renderer: {renderer:?}");
        });
        let app = app.clone();
        gtk4::glib::timeout_add_seconds_local_once(8, move || app.quit());
    });
    app.run()
}
