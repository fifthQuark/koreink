// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kore Ink's shell (docs/04, docs/10). The compositor starts it. It shows the top bar and quick
//! settings; the other pages are being built in milestone M4.
//!
//! koreink-shell [--dark] [--mono] [--px-per-mm N] [--font NAME] [--check-labels]
//!               [--quick-settings] [--press NAME]... [--type NAME=TEXT]...
//! koreink-shell --sample list|panel|grid|detail|choice|message [the same options]
//! koreink-shell --greeter [the same options]
//!
//! `--greeter` shows "Who is reading?" (docs/18). It is also shown when greetd started the
//! session, which it says with `GREETD_SOCK`.
//! `--check-labels` opens quick settings (or the sample page), checks that every control has a
//! name, and exits. `--quick-settings` starts with quick settings open, for screenshots.
//! `--press` taps the control with that name, and `--type` fills the field with that name and
//! sends it, in order, three seconds apart, for screenshots of a path through the pages.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use koreink_shell::{sample, session_env, settings, shell, theme, ui};
use koreink_text::{Direction, Text, tr};

#[derive(Debug, Default, Clone)]
struct Options {
    sample: Option<String>,
    dark: bool,
    mono: bool,
    px_per_mm: Option<f64>,
    font: Option<String>,
    check_labels: bool,
    quick_settings: bool,
    greeter: bool,
    /// Steps for `--press` and `--type`: a control's name, and text for a field.
    steps: Vec<(String, Option<String>)>,
}

fn options(text: &Text) -> Result<Options, String> {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| tr!(text, "shell-missing-value", option = name))
        };
        match a.as_str() {
            "--sample" => o.sample = Some(value("--sample")?),
            "--dark" => o.dark = true,
            "--mono" => o.mono = true,
            "--px-per-mm" => {
                let v = value("--px-per-mm")?;
                o.px_per_mm = Some(
                    v.parse::<f64>()
                        .ok()
                        .filter(|p| p.is_finite() && *p > 0.5 && *p < 100.0)
                        .ok_or_else(|| {
                            tr!(
                                text,
                                "shell-bad-value",
                                option = "--px-per-mm",
                                value = v.as_str()
                            )
                        })?,
                );
            }
            "--font" => o.font = Some(value("--font")?),
            "--check-labels" => o.check_labels = true,
            "--quick-settings" => o.quick_settings = true,
            "--greeter" => o.greeter = true,
            "--press" => o.steps.push((value("--press")?, None)),
            "--type" => {
                let v = value("--type")?;
                let (name, typed) = v.split_once('=').ok_or_else(|| {
                    tr!(
                        text,
                        "shell-bad-value",
                        option = "--type",
                        value = v.as_str()
                    )
                })?;
                o.steps.push((name.to_owned(), Some(typed.to_owned())));
            }
            other => return Err(tr!(text, "shell-unknown-option", option = other)),
        }
    }
    Ok(o)
}

/// Pixels per millimetre of the first screen, in GTK's units. Unknown sizes assume 300 per inch.
fn px_per_mm(display: &gdk::Display) -> f64 {
    match first_monitor(display) {
        Some(m) if m.width_mm() > 0 => f64::from(m.geometry().width()) / f64::from(m.width_mm()),
        Some(m) => 300.0 / 25.4 / f64::from(m.scale_factor().max(1)),
        None => 300.0 / 25.4,
    }
}

fn first_monitor(display: &gdk::Display) -> Option<gdk::Monitor> {
    display
        .monitors()
        .item(0)
        .and_then(|m| m.downcast::<gdk::Monitor>().ok())
}

fn main() -> ExitCode {
    // A mistake of Kore Ink's own is kept as a problem report (D146).
    koreink_text::problems::catch("koreink-shell", env!("CARGO_PKG_VERSION"));
    // Whether the compositor started this shell itself, before GTK takes the variable away.
    koreink_shell::shell::note_start();
    // The language chosen in Settings, else the system's (docs/15).
    let chosen = settings::path()
        .and_then(|p| settings::language(&p))
        .and_then(|l| koreink_text::parse_posix_locale(&l));
    let text = Rc::new(match chosen {
        Some(lang) => Text::new(&[lang], &koreink_text::locale_dirs()),
        None => Text::from_env(),
    });
    let o = match options(&text) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(page) = &o.sample
        && !sample::PAGES.iter().any(|(p, _)| p == page)
    {
        eprintln!("{}", tr!(text, "shell-unknown-page", page = page.as_str()));
        return ExitCode::FAILURE;
    }
    // Before GTK starts, which already asks the settings portal (D103). Sample pages and the
    // label check are for checks and screenshots, and leave the bus alone.
    if o.sample.is_none() && !o.check_labels {
        session_env::share();
        // Kore Ink's portal backend, before GTK asks the portal (docs/26). Not for the greeter,
        // which runs before anyone signs in.
        if !koreink_shell::greeter::wanted(o.greeter) {
            koreink_shell::desktop_portal::claim(shell::first_look(o.dark));
        }
    }
    let app = gtk4::Application::builder()
        .application_id("org.koreink.Shell")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let result = Rc::new(RefCell::new(ExitCode::SUCCESS));
    let r = result.clone();
    app.connect_activate(move |app| {
        let started = match &o.sample {
            Some(page) => start(app, &text, &o, page, &r),
            None if koreink_shell::greeter::wanted(o.greeter) => run_greeter(app, &text, &o),
            None => run_shell(app, &text, &o, &r),
        };
        if let Err(e) = started {
            eprintln!("{e}");
            *r.borrow_mut() = ExitCode::FAILURE;
            app.quit();
        }
    });
    app.run_with_args::<&str>(&[]);
    *result.borrow()
}

/// GTK setup shared by the shell and the sample page.
fn prepare(text: &Text, o: &Options) -> Result<(gdk::Display, f64), String> {
    let display = gdk::Display::default().ok_or_else(|| tr!(text, "shell-no-display"))?;
    ui::register_icons(&display).map_err(|e| tr!(text, "shell-no-icons", error = e.to_string()))?;
    if text.direction() == Direction::Rtl {
        gtk4::Widget::set_default_direction(gtk4::TextDirection::Rtl);
    }
    if let (Some(font), Some(settings)) = (&o.font, gtk4::Settings::default()) {
        settings.set_gtk_font_name(Some(font));
    }
    let ppm = o.px_per_mm.unwrap_or_else(|| px_per_mm(&display));
    Ok((display, ppm))
}

/// "Who is reading?", as greetd's greeter (docs/18).
fn run_greeter(app: &gtk4::Application, text: &Rc<Text>, o: &Options) -> Result<(), String> {
    let (display, ppm) = prepare(text, o)?;
    let screen = theme::Screen {
        px_per_mm: ppm,
        text_scale: 1.0,
        dark: o.dark,
        mono: o.mono,
        two_levels: false,
    };
    let tokens = Rc::new(theme::tokens(
        &koreink_shell::themes::current(),
        &screen,
        &theme::Monitor,
    ));
    ui::apply_theme(&display, &tokens, None);
    let greeter = koreink_shell::greeter::Greeter::run(app, text.clone(), tokens, ppm);
    for (i, (name, typed)) in o.steps.iter().cloned().enumerate() {
        let after = std::time::Duration::from_secs(3 * (u64::try_from(i).unwrap_or(0) + 1));
        let text = text.clone();
        let greeter = greeter.clone();
        glib::timeout_add_local_once(after, move || {
            if !greeter.ui().press(&name, typed.as_deref()) {
                eprintln!("{}", tr!(text, "shell-no-control", name = name.as_str()));
            }
        });
    }
    Ok(())
}

fn run_shell(
    app: &gtk4::Application,
    text: &Rc<Text>,
    o: &Options,
    result: &Rc<RefCell<ExitCode>>,
) -> Result<(), String> {
    let (display, ppm) = prepare(text, o)?;
    let start = shell::Start {
        px_per_mm: ppm,
        mono: o.mono,
        dark: o.dark.then_some(true),
    };
    let running = shell::Shell::run(app, text.clone(), display, start)?;
    if o.quick_settings {
        running.set_open(true);
    }
    for (i, (name, typed)) in o.steps.iter().cloned().enumerate() {
        let ui = running.ui();
        let after = std::time::Duration::from_secs(3 * (u64::try_from(i).unwrap_or(0) + 1));
        let text = text.clone();
        let shell = running.clone();
        glib::timeout_add_local_once(after, move || {
            // `ask:ACTION` is a gesture's action, such as `ask:recents`, for the simulator.
            if let Some(action) = name.strip_prefix("ask:") {
                shell.ask(action);
                return;
            }
            if !ui.press(&name, typed.as_deref()) {
                eprintln!("{}", tr!(text, "shell-no-control", name = name.as_str()));
            }
        });
    }
    if o.check_labels {
        running.set_open(true);
        let app = app.clone();
        let result = result.clone();
        let text = text.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            let ui = running.ui();
            let mut missing = Vec::new();
            for w in [
                running.bar_window(),
                running.quick_window(),
                running.home_window(),
            ] {
                missing.extend(ui.unnamed(w.upcast_ref()));
            }
            report(&text, &missing, &result);
            app.quit();
        });
    }
    Ok(())
}

fn report(text: &Text, missing: &[String], result: &Rc<RefCell<ExitCode>>) {
    for m in missing {
        eprintln!(
            "{}",
            tr!(text, "shell-unnamed-control", control = m.as_str())
        );
    }
    if !missing.is_empty() {
        *result.borrow_mut() = ExitCode::FAILURE;
    }
    eprintln!(
        "{}",
        tr!(text, "shell-labels-checked", missing = missing.len())
    );
}

fn start(
    app: &gtk4::Application,
    text: &Rc<Text>,
    o: &Options,
    page: &str,
    result: &Rc<RefCell<ExitCode>>,
) -> Result<(), String> {
    let (display, ppm) = prepare(text, o)?;
    let screen = theme::Screen {
        px_per_mm: ppm,
        text_scale: 1.0,
        dark: o.dark,
        mono: o.mono,
        two_levels: false,
    };
    let tokens = Rc::new(theme::tokens(
        &theme::Theme::plain(),
        &screen,
        &theme::Monitor,
    ));
    ui::apply_theme(&display, &tokens, None);
    let ui = ui::Ui::new(text.clone(), tokens, ppm);
    let width = first_monitor(&display).map_or(600, |m| m.geometry().width());
    let content = sample::page(&ui, page, width)
        .ok_or_else(|| tr!(text, "shell-unknown-page", page = page))?;
    let window = gtk4::ApplicationWindow::builder()
        .application(app)
        .title(tr!(text, "shell-sample-title"))
        .decorated(false)
        .child(&content)
        .build();
    window.add_css_class("koreink");
    window.present();
    if o.check_labels {
        let app = app.clone();
        let result = result.clone();
        let text = text.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            report(&text, &ui.unnamed(&content), &result);
            app.quit();
        });
    }
    Ok(())
}
