// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Fonts and its two font lists (docs/15, "Fonts"; docs/design Fonts, UiFont,
//! ReadingFont).

use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::tr;

use super::{Format, Screen, SettingsTab};
use crate::fonts::{self, Fonts, Note, TextSize};
use crate::ui::{Choice, Group, Ui};

/// Which of the two font lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// Kore Ink's own font.
    Ui,
    /// The font for books and articles.
    Books,
}

impl SettingsTab {
    /// The saved fonts.
    pub fn fonts(&self) -> Fonts {
        crate::settings::path()
            .as_deref()
            .map(Fonts::load)
            .unwrap_or_default()
    }

    /// Change the fonts, save them and show the new look at once.
    fn change_fonts(self: &Rc<Self>, f: impl FnOnce(&mut Fonts)) {
        let mut fonts = self.fonts();
        f(&mut fonts);
        let saved = crate::settings::path()
            .ok_or_else(|| std::io::Error::other("HOME")) // text-check: not for people (an error kind)
            .and_then(|p| fonts.save(&p));
        if let Err(e) = saved {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        if !self.fonts_changed() {
            self.redraw();
        }
    }

    /// Restyle the shell after the fonts change, which draws the page again. False when nothing
    /// is connected to do that.
    pub fn fonts_changed(&self) -> bool {
        let look = self.look_changed.borrow().clone();
        look.map(|look| look()).is_some()
    }

    pub(super) fn fonts_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let now = self.fonts();
        page.append(&self.title_row(ui, &tr!(t, "shell-fonts-title")));
        let mut groups = Vec::new();

        // Kore Ink.
        let font = ui.row(&tr!(t, "shell-fonts-font"), &now.ui_font, true);
        ui.named(&font, &tr!(t, "shell-fonts-ui-title"));
        self.opens(&font, Screen::Font(Which::Ui));
        let bold = self.bold_row(ui, &tr!(t, "shell-fonts-bold"), now.ui_bold, |f, on| {
            f.ui_bold = on;
        });
        let sizes: Vec<String> = TextSize::ALL
            .iter()
            .map(|s| match s {
                TextSize::Smallest => tr!(t, "shell-size-smallest"),
                TextSize::Small => tr!(t, "shell-fonts-small"),
                TextSize::Normal => tr!(t, "shell-fonts-normal"),
                TextSize::Large => tr!(t, "shell-fonts-large"),
                TextSize::Larger => tr!(t, "shell-fonts-larger"),
            })
            .collect();
        let at = TextSize::ALL
            .iter()
            .position(|s| *s == now.text_size)
            .unwrap_or(2);
        let me = Rc::clone(self);
        let pick: Rc<dyn Fn(usize)> = Rc::new(move |i| {
            if let Some(size) = TextSize::ALL.get(i) {
                let size = *size;
                me.change_fonts(move |f| f.text_size = size);
            }
        });
        // At the larger text sizes and sizes of everything, and in the widest font, the choices
        // need the whole width, so they go under the words.
        // At the larger text sizes and sizes of everything, and in the widest font, the choices
        // need the whole width, so they go under the words.
        let big = matches!(now.text_size, TextSize::Large | TextSize::Larger)
            || !matches!(
                self.everything(),
                crate::fonts::Everything::Small | crate::fonts::Everything::Normal
            )
            || now.ui_font == "OpenDyslexic";
        // The row's own padding and border take some of the page's width.
        let inside =
            self.width.get() - ui.tokens.row_padding as i32 * 2 - ui.tokens.border as i32 * 2;
        let choose = self.pick_one(ui, &sizes, at, inside, pick);
        let mut after: Option<gtk4::Widget> = None;
        if choose.has_css_class("ki-segments") {
            let size = gtk4::Box::new(
                if big {
                    gtk4::Orientation::Vertical
                } else {
                    gtk4::Orientation::Horizontal
                },
                ui.tokens.gap as i32,
            );
            let n = ui.text_label(&tr!(t, "shell-fonts-text-size"));
            n.set_hexpand(true);
            size.append(&n);
            choose.set_valign(gtk4::Align::Center);
            size.append(&choose);
            groups.push(Group {
                heading: Some(tr!(t, "shell-fonts-koreink")),
                rows: vec![font.upcast(), bold.upcast(), size.upcast()],
            });
        } else {
            // The sizes one under another make a group of their own, so each fits on a page.
            groups.push(Group {
                heading: Some(tr!(t, "shell-fonts-koreink")),
                rows: vec![font.upcast(), bold.upcast()],
            });
            let part = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            let h = ui.heading(&tr!(t, "shell-fonts-text-size"));
            h.add_css_class("ki-group-heading");
            part.append(&h);
            part.append(&choose);
            after = Some(part.upcast());
        }

        // Books and articles.
        let font = ui.row(&tr!(t, "shell-fonts-font"), &now.book_font, true);
        ui.named(&font, &tr!(t, "shell-fonts-book-title"));
        self.opens(&font, Screen::Font(Which::Books));
        let bold = self.bold_row(ui, &tr!(t, "shell-fonts-bold"), now.book_bold, |f, on| {
            f.book_bold = on;
        });
        if let Some(sw) = bold.last_child() {
            ui.named(&sw, &tr!(t, "shell-fonts-book-bold"));
        }
        let offer = self.bold_row(ui, &tr!(t, "shell-fonts-offer"), now.offer, |f, on| {
            f.offer = on;
        });
        let mut rows: Vec<gtk4::Widget> = vec![font.upcast(), bold.upcast(), offer.upcast()];
        // The sample makes room for the rest at the larger sizes; the font list still shows it.
        if !big {
            rows.push(self.book_sample(ui, &now).upcast());
        }
        groups.push(Group {
            heading: Some(tr!(t, "shell-fonts-books")),
            rows,
        });

        // Readers, and whether each follows the offered font.
        let readers = Format::Epub.readers();
        if !readers.is_empty() {
            let rows = readers
                .iter()
                .map(|app| {
                    let follows = now.offer && follows_offered_font(app);
                    let says = if follows {
                        tr!(t, "shell-fonts-uses-this")
                    } else {
                        tr!(t, "shell-fonts-uses-own")
                    };
                    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
                    let n = ui.text_label(&app.display_name());
                    n.set_hexpand(true);
                    row.append(&n);
                    let v = ui.text_label(&says);
                    v.set_xalign(1.0);
                    row.append(&v);
                    row.upcast()
                })
                .collect();
            groups.push(Group {
                heading: Some(tr!(t, "shell-fonts-readers")),
                rows,
            });
        }
        let mut parts: Vec<gtk4::Widget> = groups
            .into_iter()
            .map(|g| ui.list(vec![g]).upcast())
            .collect();
        if let Some(a) = after {
            parts.insert(1.min(parts.len()), a);
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// A row with an On and Off switch that changes one font setting.
    fn bold_row(
        self: &Rc<Self>,
        ui: &Ui,
        name: &str,
        on: bool,
        set: impl Fn(&mut Fonts, bool) + 'static,
    ) -> gtk4::Box {
        let row = ui.switch_row(name, on);
        if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            let set = Rc::new(set);
            sw.connect_toggled(move |b| {
                let on = b.is_active();
                let set = Rc::clone(&set);
                me.change_fonts(move |f| set(f, on));
            });
        }
        row
    }

    /// A sentence in the font for books, as a reader would show it.
    fn book_sample(&self, ui: &Ui, now: &Fonts) -> gtk4::Label {
        let sample = self.para(ui, &tr!(self.text, "shell-setup-sample"));
        // The sample sits inside a panel row, so it is that much narrower.
        let inside =
            self.width.get() - ui.tokens.row_padding as i32 * 2 - ui.tokens.border as i32 * 2;
        sample.set_size_request(inside.max(1), -1);
        sample.set_lines(2);
        sample.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let attrs = gtk4::pango::AttrList::new();
        attrs.insert(gtk4::pango::AttrString::new_family(&now.book_font));
        attrs.insert(gtk4::pango::AttrFloat::new_scale(1.15));
        if now.book_bold {
            attrs.insert(gtk4::pango::AttrInt::new_weight(gtk4::pango::Weight::Bold));
        }
        sample.set_attributes(Some(&attrs));
        ui.decorative(&sample);
        sample
    }

    /// One of the two font lists.
    pub(super) fn font_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, which: Which) {
        let t = &self.text;
        let now = self.fonts();
        let (title, chosen, offered): (String, String, &[&str]) = match which {
            Which::Ui => (
                tr!(t, "shell-fonts-ui-title"),
                now.ui_font.clone(),
                &fonts::UI_FONTS,
            ),
            Which::Books => (
                tr!(t, "shell-fonts-book-title"),
                now.book_font.clone(),
                &fonts::BOOK_FONTS,
            ),
        };
        page.append(&self.title_row(ui, &title));

        // The fonts on this device, and the one in use: the chosen font, or when it is not
        // installed, the first offered font that is, which is what the page then shows (D88).
        let families: Vec<String> = page
            .pango_context()
            .list_families()
            .iter()
            .map(|f| f.name().to_string())
            .collect();
        let shown = fonts::installed(&families, offered, &chosen);
        let missing = !families.iter().any(|f| *f == chosen);
        let chosen = if missing {
            shown.first().cloned().unwrap_or(chosen)
        } else {
            chosen
        };
        let wanted = match which {
            Which::Ui => now.ui_font.clone(),
            Which::Books => now.book_font.clone(),
        };

        // How the chosen font looks, with room inside its box (D88).
        let gap = ui.tokens.gap as i32;
        let sample = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        sample.set_margin_top(gap * 2);
        sample.set_margin_bottom(gap * 2);
        sample.set_margin_start(gap * 2);
        sample.set_margin_end(gap * 2);
        match which {
            Which::Ui => {
                let a = ui.text_label(&tr!(t, "shell-fonts-ui-sample"));
                a.add_css_class("ki-message-title");
                let b = ui.text_label(&tr!(t, "shell-fonts-ui-letters"));
                for l in [&a, &b] {
                    let attrs = gtk4::pango::AttrList::new();
                    attrs.insert(gtk4::pango::AttrString::new_family(&chosen));
                    l.set_attributes(Some(&attrs));
                    sample.append(l);
                }
            }
            Which::Books => sample.append(&self.book_sample(ui, &now)),
        }
        ui.decorative(&sample);
        page.append(&ui.list(vec![Group {
            heading: None,
            rows: vec![sample.upcast()],
        }]));

        // The fonts, each in itself.
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        let mut first: Option<gtk4::CheckButton> = None;
        for name in shown {
            let note = match fonts::note(&name) {
                Some(Note::Clear) => tr!(t, "shell-fonts-note-clear"),
                Some(Note::Dyslexia) => tr!(t, "shell-fonts-note-dyslexia"),
                Some(Note::Easier) => tr!(t, "shell-fonts-note-easier"),
                Some(Note::Languages) => tr!(t, "shell-fonts-note-languages"),
                None => String::new(),
            };
            let is_chosen = name == chosen;
            let b = ui.choice_beside(
                &Choice {
                    name: name.clone(),
                    note,
                },
                is_chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            show_in(&b, &name);
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if !b.is_active() || is_chosen {
                    return;
                }
                let name = name.clone();
                me.change_fonts(move |f| match which {
                    Which::Ui => f.ui_font = name,
                    Which::Books => f.book_font = name,
                });
            });
            panel.append(&b);
        }
        page.append(&panel);
        if missing && wanted != chosen {
            page.append(&self.para(
                ui,
                &tr!(
                    t,
                    "shell-fonts-not-installed",
                    wanted = wanted.clone(),
                    used = chosen.clone()
                ),
            ));
        }

        let bold = match which {
            Which::Ui => self.bold_row(ui, &tr!(t, "shell-fonts-bold"), now.ui_bold, |f, on| {
                f.ui_bold = on;
            }),
            Which::Books => {
                self.bold_row(ui, &tr!(t, "shell-fonts-bold"), now.book_bold, |f, on| {
                    f.book_bold = on;
                })
            }
        };
        page.append(&ui.list(vec![Group {
            heading: None,
            rows: vec![bold.upcast()],
        }]));
    }
}

/// Show a choice's name in the font it names.
fn show_in(choice: &gtk4::CheckButton, family: &str) {
    let mut stack: Vec<gtk4::Widget> = choice.child().into_iter().collect();
    while let Some(w) = stack.pop() {
        if w.has_css_class("ki-choice-name")
            && let Ok(l) = w.clone().downcast::<gtk4::Label>()
        {
            let attrs = gtk4::pango::AttrList::new();
            attrs.insert(gtk4::pango::AttrString::new_family(family));
            l.set_attributes(Some(&attrs));
            return;
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            stack.push(x);
        }
    }
}

/// True when a reader says, in its `.desktop` file, that it uses the offered font (docs/15).
fn follows_offered_font(app: &gio::AppInfo) -> bool {
    let Some(id) = app.id() else { return false };
    desktop_dirs()
        .into_iter()
        .find_map(|d| desktop_file(&d.join("applications"), &id))
        .is_some_and(|text| says_reading_font(&text))
}

/// Where `.desktop` files are looked for, the person's own first.
fn desktop_dirs() -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = gtk4::glib::user_data_dir().to_str() {
        v.push(std::path::PathBuf::from(d));
    }
    v.extend(gtk4::glib::system_data_dirs());
    v
}

/// The text of desktop file `id` under `dir`, where a `-` in the id may also be a folder.
fn desktop_file(dir: &std::path::Path, id: &str) -> Option<String> {
    if id.contains('/') || id.starts_with('.') {
        return None;
    }
    let read = |p: std::path::PathBuf| {
        std::fs::metadata(&p)
            .ok()
            .filter(|m| m.is_file() && m.len() < 64 * 1024)
            .and_then(|_| std::fs::read_to_string(p).ok())
    };
    read(dir.join(id)).or_else(|| {
        let (folder, rest) = id.split_once('-')?;
        read(dir.join(folder).join(rest))
    })
}

/// True when the `[Desktop Entry]` group sets `X-KoreInk-ReadingFont=true`.
fn says_reading_font(text: &str) -> bool {
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "X-KoreInk-ReadingFont"
        {
            return v.trim() == "true";
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_say_whether_they_use_the_offered_font() {
        assert!(says_reading_font(
            "[Desktop Entry]\nName=Kore Ink Reader\nX-KoreInk-ReadingFont=true\n"
        ));
        assert!(!says_reading_font("[Desktop Entry]\nName=KOReader\n"));
        assert!(!says_reading_font(
            "[Desktop Entry]\nName=A\n[Desktop Action x]\nX-KoreInk-ReadingFont=true\n"
        ));
        assert!(!says_reading_font(
            "[Desktop Entry]\nX-KoreInk-ReadingFont=false\n"
        ));
        assert_eq!(
            desktop_file(std::path::Path::new("/"), "../etc/passwd"),
            None
        );
    }
}
