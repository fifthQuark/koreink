// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tour (docs/18, "Tour"; docs/design `Tour`, `Tour-2` to `Tour-7`): seven slides, each with
//! a real page at a smaller size, one thing marked, and a sentence or two. The pages are made
//! from the shell's own components with sample books, so they always match the language, theme
//! and direction. Words about gestures come from the person's own gesture settings.
//!
//! Each page is built at the screen's full size and laid out, unseen, behind the slide; the
//! slide shows a picture of it, made smaller, with the mark drawn over the part it is about.

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::{Text, tr};

use crate::sample;
use crate::ui::{Footer, Ui};

/// The tour's slides, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slide {
    /// Books, Library, Catalog and Apps.
    Home,
    /// The gear.
    Settings,
    /// Quick settings, from the top.
    Quick,
    /// Back to Home, from the bottom.
    Home2,
    /// The screen panel, from the corner.
    Screen,
    /// The reading menu.
    Reading,
    /// Holding a word.
    Words,
}

/// All slides.
pub const SLIDES: [Slide; 7] = [
    Slide::Home,
    Slide::Settings,
    Slide::Quick,
    Slide::Home2,
    Slide::Screen,
    Slide::Reading,
    Slide::Words,
];

/// How much smaller the page is drawn.
const SCALE: f64 = 0.58;

/// The gesture set to `action` in `gestures.toml`, else in the standard set (docs/04).
fn gesture_for(action: &str) -> Option<String> {
    const STANDARD: [(&str, &str); 5] = [
        ("edge-top", "quick-settings"),
        ("edge-bottom", "home"),
        ("edge-bottom-hold", "recents"),
        ("corner-bottom-right", "screen-panel"),
        ("corner-bottom-left", "back"),
    ];
    let mut table: Vec<(String, String)> = STANDARD
        .iter()
        .map(|(g, a)| ((*g).to_owned(), (*a).to_owned()))
        .collect();
    let file = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .map(|d| d.join("koreink").join("gestures.toml"));
    if let Some(text) = file.and_then(|f| std::fs::read_to_string(f).ok())
        && let Ok(doc) = text.parse::<toml_edit::DocumentMut>()
    {
        for (key, item) in doc.iter() {
            if let Some(a) = item.as_str() {
                if let Some(row) = table.iter_mut().find(|(g, _)| g == key) {
                    row.1 = a.to_owned();
                } else {
                    table.push((key.to_owned(), a.to_owned()));
                }
            }
        }
    }
    table.into_iter().find(|(_, a)| a == action).map(|(g, _)| g)
}

/// A gesture in words, such as "Swipe down from the top".
fn gesture_words(t: &Text, gesture: &str) -> Option<String> {
    Some(match gesture {
        "edge-top" => tr!(t, "shell-tour-g-edge-top"),
        "edge-bottom" => tr!(t, "shell-tour-g-edge-bottom"),
        "edge-bottom-hold" => tr!(t, "shell-tour-g-edge-bottom-hold"),
        "corner-bottom-right" => tr!(t, "shell-tour-g-corner-right"),
        "corner-bottom-left" => tr!(t, "shell-tour-g-corner-left"),
        "two-down" => tr!(t, "shell-tour-g-two-down"),
        "two-up" => tr!(t, "shell-tour-g-two-up"),
        "two-tap" => tr!(t, "shell-tour-g-two-tap"),
        "slide-left" => tr!(t, "shell-tour-g-slide-left"),
        _ => return None,
    })
}

/// The title and words of `slide`. `locked` says Reading mode is on, so the gear is a lock.
pub fn words(t: &Text, slide: Slide, locked: bool) -> (String, String) {
    let how = |action: &str| gesture_for(action).and_then(|g| gesture_words(t, &g));
    match slide {
        Slide::Home => (tr!(t, "shell-tour-home"), tr!(t, "shell-tour-home-words")),
        Slide::Settings => (
            tr!(t, "shell-tour-settings"),
            if locked {
                tr!(t, "shell-tour-settings-words-locked")
            } else {
                tr!(t, "shell-tour-settings-words")
            },
        ),
        Slide::Quick => (
            tr!(t, "shell-tour-quick"),
            match how("quick-settings") {
                Some(g) => tr!(t, "shell-tour-quick-gesture", gesture = g.as_str()),
                None => tr!(t, "shell-tour-quick-words"),
            },
        ),
        Slide::Home2 => (
            tr!(t, "shell-tour-back-home"),
            match how("home") {
                Some(g) => tr!(t, "shell-tour-back-home-gesture", gesture = g.as_str()),
                // There is always a way out (docs/04).
                None => tr!(t, "shell-tour-back-home-twice"),
            },
        ),
        Slide::Screen => (
            tr!(t, "shell-tour-screen"),
            match how("screen-panel") {
                Some(g) => tr!(t, "shell-tour-screen-gesture", gesture = g.as_str()),
                None => tr!(t, "shell-tour-screen-words"),
            },
        ),
        Slide::Reading => (
            tr!(t, "shell-tour-reading"),
            tr!(t, "shell-tour-reading-words"),
        ),
        Slide::Words => (tr!(t, "shell-tour-words"), tr!(t, "shell-tour-words-words")),
    }
}

/// The page shown on `slide`, at full size, and the parts of it that are marked together.
fn page(ui: &Ui, slide: Slide, width: i32) -> (gtk4::Widget, Vec<gtk4::Widget>) {
    let t = &ui.text;
    let inner = width - 2 * ui.tokens.margin as i32;
    let bar = ui.bar(
        Some(sample::TIME),
        &sample::ICONS,
        Some(sample::BATTERY),
        false,
    );
    let home = |selected: usize| -> (gtk4::Box, gtk4::Box) {
        let tabs = ui.home_tabs(selected, inner);
        let p = ui.frame(
            Some(&bar),
            &tabs,
            &sample::books(ui, width),
            Some(Footer { page: 1, pages: 2 }),
        );
        (p, tabs)
    };
    match slide {
        Slide::Home => {
            let (p, tabs) = home(0);
            // The tabs, not the gear.
            let mut all = Vec::new();
            let mut c = tabs.first_child();
            while let Some(w) = c {
                c = w.next_sibling();
                all.push(w);
            }
            all.pop();
            if all.is_empty() {
                all.push(tabs.upcast());
            }
            (p.upcast(), all)
        }
        Slide::Settings => {
            let (p, tabs) = home(0);
            let gear = tabs.last_child().unwrap_or_else(|| tabs.clone().upcast());
            (p.upcast(), vec![gear])
        }
        Slide::Quick => {
            let below = home(0).0;
            let sheet = sample::quick_settings(ui, width);
            let top = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            let open_bar = ui.bar(
                Some(sample::TIME),
                &sample::ICONS,
                Some(sample::BATTERY),
                true,
            );
            top.append(&open_bar);
            sheet.add_css_class("ki-page");
            top.append(&sheet);
            (ui.panel(&top, &below).upcast(), vec![open_bar.upcast()])
        }
        Slide::Home2 | Slide::Screen => {
            // An app's page, with the edge or the corner the gesture starts from.
            let body = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
            body.append(&ui.paragraph(&tr!(t, "shell-tour-sample-text")));
            body.set_vexpand(true);
            let p = ui.frame(
                Some(&bar),
                &ui.title_row(&tr!(t, "sample-book-details")),
                &body,
                None,
            );
            let o = gtk4::Overlay::new();
            o.set_child(Some(&p));
            let edge = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            edge.set_valign(gtk4::Align::End);
            edge.set_size_request(-1, ui.tokens.touch as i32);
            if slide == Slide::Screen {
                edge.set_halign(gtk4::Align::End);
                edge.set_size_request(ui.tokens.touch as i32 * 2, ui.tokens.touch as i32 * 2);
                // The corner is on the right in every language.
                edge.set_direction(gtk4::TextDirection::Ltr);
                o.set_direction(gtk4::TextDirection::Ltr);
            }
            ui.decorative(&edge);
            o.add_overlay(&edge);
            (o.upcast(), vec![edge.upcast()])
        }
        Slide::Reading => {
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
            col.add_css_class("ki-page");
            let menu = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
            menu.append(&ui.title_row(&tr!(t, "sample-book-title")));
            let tools = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            tools.set_homogeneous(true);
            for (icon, word) in [
                ("list", tr!(t, "shell-tour-contents")),
                ("magnifying-glass", tr!(t, "shell-tour-search")),
                ("bookmark-simple", tr!(t, "shell-tour-bookmarks")),
            ] {
                tools.append(&ui.action(icon, &word));
            }
            menu.append(&tools);
            menu.append(&ui.slider_row("book-open", &tr!(t, "shell-tour-place"), 36));
            col.append(&menu);
            let text = ui.paragraph(&tr!(t, "shell-tour-sample-text"));
            text.set_vexpand(true);
            text.set_valign(gtk4::Align::Start);
            col.append(&text);
            let look = ui.segments(
                &[
                    tr!(t, "shell-tour-text"),
                    tr!(t, "shell-tour-spacing"),
                    tr!(t, "shell-tour-page"),
                ],
                0,
            );
            col.append(&look);
            (col.upcast(), vec![menu.upcast()])
        }
        Slide::Words => {
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
            col.add_css_class("ki-page");
            col.append(&ui.paragraph(&tr!(t, "shell-tour-sample-text")));
            let pop = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            pop.add_css_class("ki-group");
            pop.set_overflow(gtk4::Overflow::Hidden);
            pop.set_homogeneous(true);
            for (icon, word) in [
                ("highlighter", tr!(t, "shell-tour-highlight")),
                ("note-pencil", tr!(t, "shell-tour-note")),
                ("book-bookmark", tr!(t, "shell-tour-dictionary")),
            ] {
                pop.append(&ui.action(icon, &word));
            }
            col.append(&pop);
            (col.upcast(), vec![pop.upcast()])
        }
    }
}

/// What a slide adds to the setup page: the picture, shown in the slide, and the full-size page
/// it is made from, which must be laid out in the window, unseen, for the picture to have
/// anything in it.
pub struct Shown {
    /// The smaller picture with its mark.
    pub picture: gtk4::Widget,
    /// The page at full size, to lay under the setup page, which hides it.
    pub unseen: gtk4::Widget,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown").finish_non_exhaustive() // text-check: not for people (debug output)
    }
}

/// The picture of `slide` for a screen `width` by `height`.
pub fn show(ui: &Ui, slide: Slide, width: i32, height: i32) -> Shown {
    let (full, marked) = page(ui, slide, width);
    full.set_size_request(width, height);
    // Under the slide, so it is drawn but never seen; never touched, and not read out: only its
    // picture is shown.
    let unseen = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    unseen.set_can_target(false);
    unseen.set_can_focus(false);
    unseen.set_halign(gtk4::Align::Start);
    unseen.set_valign(gtk4::Align::Start);
    unseen.update_state(&[gtk4::accessible::State::Hidden(true)]);
    unseen.append(&full);

    let w = (f64::from(width) * SCALE).round() as i32;
    let h = (f64::from(height) * SCALE).round() as i32;
    let paint = gtk4::WidgetPaintable::new(Some(&full));
    let picture = gtk4::Picture::for_paintable(&paint);
    picture.set_size_request(w, h);
    picture.set_can_shrink(true);
    // Smaller, never stretched: the mark below works out the same place.
    picture.set_content_fit(gtk4::ContentFit::Contain);
    let frame = gtk4::Overlay::new();
    frame.set_child(Some(&picture));
    let mark = gtk4::DrawingArea::new();
    mark.set_can_target(false);
    let accent = ui.tokens.colors.accent.0;
    let ink = ui.tokens.colors.text.0;
    let border = f64::from(ui.tokens.border.max(1));
    let line = border * 3.0;
    let radius = f64::from(ui.tokens.corner);
    let full_w = Rc::new(full.clone());
    mark.set_draw_func(move |_, cr, aw, ah| {
        let (pw, ph) = (
            f64::from(full_w.width().max(1)),
            f64::from(full_w.height().max(1)),
        );
        let s = (f64::from(aw) / pw).min(f64::from(ah) / ph);
        let (x0, y0) = (
            (f64::from(aw) - pw * s) / 2.0,
            (f64::from(ah) - ph * s) / 2.0,
        );
        let rounded = |x: f64, y: f64, bw: f64, bh: f64| {
            let r = radius.min(bw / 2.0).min(bh / 2.0);
            cr.new_sub_path();
            cr.arc(x + bw - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
            cr.arc(x + bw - r, y + bh - r, r, 0.0, std::f64::consts::FRAC_PI_2);
            cr.arc(
                x + r,
                y + bh - r,
                r,
                std::f64::consts::FRAC_PI_2,
                std::f64::consts::PI,
            );
            cr.arc(
                x + r,
                y + r,
                r,
                std::f64::consts::PI,
                1.5 * std::f64::consts::PI,
            );
            cr.close_path();
        };
        let rgb = |c: [u8; 3]| {
            cr.set_source_rgb(
                f64::from(c[0]) / 255.0,
                f64::from(c[1]) / 255.0,
                f64::from(c[2]) / 255.0,
            );
        };
        // The device's edge, around the picture.
        rounded(x0, y0, pw * s, ph * s);
        rgb(ink);
        cr.set_line_width(border);
        let _ = cr.stroke();
        let Some(b) = marked
            .iter()
            .filter_map(|m| m.compute_bounds(&*full_w))
            .reduce(|a, b| a.union(&b))
        else {
            return;
        };
        let pad = line;
        // Kept inside the picture, so a mark on an edge or a corner shows whole.
        let x = (x0 + f64::from(b.x()) * s - pad).max(x0 + line / 2.0);
        let y = (y0 + f64::from(b.y()) * s - pad).max(y0 + line / 2.0);
        let right = (x0 + f64::from(b.x() + b.width()) * s + pad).min(x0 + pw * s - line / 2.0);
        let bottom = (y0 + f64::from(b.y() + b.height()) * s + pad).min(y0 + ph * s - line / 2.0);
        rounded(x, y, right - x, bottom - y);
        rgb(accent);
        cr.set_line_width(line);
        let _ = cr.stroke();
    });
    // Drawn again once the page has its size.
    {
        let mark = mark.clone();
        full.connect_map(move |_| mark.queue_draw());
    }
    {
        let mark = mark.clone();
        paint.connect_invalidate_contents(move |_| mark.queue_draw());
    }
    frame.add_overlay(&mark);
    frame.set_accessible_role(gtk4::AccessibleRole::Img);
    Shown {
        picture: frame.upcast(),
        unseen: unseen.upcast(),
    }
}
