// SPDX-License-Identifier: MIT OR Apache-2.0
//! A plain window for the simulator and checks: `test_window APP_ID TITLE` opens one window
//! with that app id and title, so the shell has an app to list in Recents or close.

use gtk4::prelude::*;

fn main() -> gtk4::glib::ExitCode {
    let mut args = std::env::args().skip(1);
    let id = args
        .next()
        .unwrap_or_else(|| "org.koreink.TestWindow".to_owned());
    let title = args.next().unwrap_or_default();
    // GTK names the window's app after the program unless told otherwise.
    gtk4::glib::set_prgname(Some(id.as_str()));
    let app = gtk4::Application::builder()
        .application_id(id.as_str())
        .build();
    app.connect_activate(move |app| {
        let w = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(title.as_str())
            .build();
        w.set_child(Some(&gtk4::Label::new(Some(title.as_str()))));
        w.present();
    });
    app.run_with_args::<&str>(&[])
}
