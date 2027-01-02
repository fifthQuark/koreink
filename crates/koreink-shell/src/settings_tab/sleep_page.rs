// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Sleep and battery, and Settings > Sleep screen (docs/04, "Sleep, cover and
//! battery"; docs/10, "Sleep screen settings"; docs/design PowerSettings, SleepSettings).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{PickFor, Screen, SettingsTab};
use crate::sleep::{CoverFit, Picture, SLEEP_AFTER, SleepSettings, Why};
use crate::ui::{Choice, Group, Ui};

impl SettingsTab {
    /// "10 minutes", "1 hour" or "Never".
    pub(super) fn sleep_after_words(&self, minutes: u32) -> String {
        let t = &self.text;
        match minutes {
            0 => tr!(t, "shell-sleep-never"),
            60 => tr!(t, "shell-sleep-hour"),
            m => tr!(t, "shell-sleep-minutes", minutes = m),
        }
    }

    /// The name of a sleep picture.
    pub(super) fn picture_name(&self, p: Picture) -> String {
        let t = &self.text;
        match p {
            Picture::Cover => tr!(t, "shell-sleep-picture-cover"),
            Picture::CoverAlone => tr!(t, "shell-sleep-picture-cover-alone"),
            Picture::Page => tr!(t, "shell-sleep-picture-page"),
            Picture::Blank => tr!(t, "shell-sleep-picture-blank"),
            Picture::Photo => tr!(t, "shell-sleep-picture-photo"),
        }
    }

    /// Choose the owner's own sleep picture from a file.
    fn choose_photo(self: &Rc<Self>) {
        self.open(Screen::Pick {
            dir: None,
            page: 1,
            purpose: PickFor::Photo,
        });
    }

    /// A picture file was chosen: keep a copy and show it when sleeping (D85).
    pub(super) fn photo_chosen(self: &Rc<Self>, file: &Path) {
        self.stack
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Pick { .. }));
        match crate::sleep::set_photo(file) {
            Ok(()) => {
                if let Some(p) = crate::settings::path() {
                    let name = file
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let _ = crate::settings::save_text_value(&p, PHOTO_NAME_KEY, &name);
                }
                self.change_sleep(|s| s.picture = Picture::Photo);
            }
            Err(reason) => {
                self.note.replace(Some(tr!(
                    self.text,
                    "shell-sleep-photo-cannot",
                    reason = reason
                )));
            }
        }
        self.redraw();
    }

    /// Change the sleep settings and save them; the compositor learns a new Sleep after.
    fn change_sleep(self: &Rc<Self>, f: impl FnOnce(&mut SleepSettings)) {
        let mut s = crate::sleep::settings();
        let after = s.after;
        f(&mut s);
        let saved = crate::settings::path()
            .ok_or_else(|| std::io::Error::other("HOME")) // text-check: not for people (an error kind)
            .and_then(|p| s.save(&p));
        if let Err(e) = saved {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        if s.after != after {
            crate::shell::send(&self.text, &s.command());
        }
        self.redraw();
    }

    /// A switch row that changes one sleep setting.
    fn sleep_switch(
        self: &Rc<Self>,
        ui: &Ui,
        name: &str,
        on: bool,
        set: impl Fn(&mut SleepSettings, bool) + 'static,
    ) -> gtk4::Box {
        let row = ui.switch_row(name, on);
        if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            let set = Rc::new(set);
            sw.connect_toggled(move |b| {
                let on = b.is_active();
                let set = Rc::clone(&set);
                me.change_sleep(move |s| set(s, on));
            });
        }
        row
    }

    /// A stepper row for a low battery level, in steps of 5.
    fn percent_stepper(
        self: &Rc<Self>,
        ui: &Ui,
        name: &str,
        value: u8,
        set: fn(&mut SleepSettings, u8),
    ) -> gtk4::Box {
        let row = ui.stepper_row(
            name,
            &tr!(self.text, "shell-percent", value = u32::from(value)),
        );
        let Some(stepper) = row.last_child() else {
            return row;
        };
        for (button, step) in [(stepper.first_child(), -5_i16), (stepper.last_child(), 5)] {
            let Some(b) = button.and_downcast::<gtk4::Button>() else {
                continue;
            };
            let me = Rc::clone(self);
            b.connect_clicked(move |_| {
                let v = i16::from(value) + step;
                if let Ok(v) = u8::try_from(v.clamp(5, 50)) {
                    me.change_sleep(|s| {
                        set(s, v);
                        *s = s.low_kept_apart();
                    });
                }
            });
        }
        row
    }

    pub(super) fn sleep_battery_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let s = crate::sleep::settings();
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-sleep-battery")));
        let mut groups = Vec::new();

        let after = ui.row(
            &tr!(t, "shell-sleep-after"),
            &self.sleep_after_words(s.after),
            true,
        );
        self.opens(&after, Screen::SleepAfter);
        let mut rows: Vec<gtk4::Widget> = vec![after.upcast()];
        // The cover rows show only on a device with a cover sensor (docs/04).
        if self.has_cover.get() {
            rows.push(
                self.sleep_switch(
                    ui,
                    &tr!(t, "shell-sleep-cover-sleeps"),
                    s.cover_sleeps,
                    |s, on| {
                        s.cover_sleeps = on;
                    },
                )
                .upcast(),
            );
            rows.push(
                self.sleep_switch(
                    ui,
                    &tr!(t, "shell-sleep-cover-wakes"),
                    s.cover_wakes,
                    |s, on| {
                        s.cover_wakes = on;
                    },
                )
                .upcast(),
            );
        }
        groups.push(Group {
            heading: Some(tr!(t, "shell-sleep-group")),
            rows,
        });

        if let Some(b) = crate::power::battery(&crate::power::supply_dir()) {
            // Low battery (docs/04): On or Off, First at and Again at in steps of 5, Again
            // always lower. Turning off at 3% cannot be switched off.
            let mut low: Vec<gtk4::Widget> = vec![
                self.sleep_switch(ui, &tr!(t, "shell-battery-notices"), s.low_on, |s, on| {
                    s.low_on = on;
                })
                .upcast(),
            ];
            if s.low_on {
                low.push(
                    self.percent_stepper(
                        ui,
                        &tr!(t, "shell-battery-first"),
                        s.low_first,
                        |s, v| {
                            s.low_first = v;
                            if s.low_again >= v {
                                s.low_again = v - 5;
                            }
                        },
                    )
                    .upcast(),
                );
                low.push(
                    self.percent_stepper(
                        ui,
                        &tr!(t, "shell-battery-again"),
                        s.low_again,
                        |s, v| {
                            s.low_again = v;
                            if s.low_first <= v {
                                s.low_first = v + 5;
                            }
                        },
                    )
                    .upcast(),
                );
            }
            groups.push(Group {
                heading: Some(tr!(t, "shell-battery-low-group")),
                rows: low,
            });
            let now = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            let n = ui.text_label(&tr!(t, "shell-sleep-battery-now"));
            n.set_hexpand(true);
            now.append(&n);
            let v = ui.text_label(&tr!(t, "shell-percent", value = u32::from(b.percent)));
            v.set_xalign(1.0);
            now.append(&v);
            groups.push(Group {
                heading: Some(tr!(t, "shell-sleep-battery-group")),
                rows: vec![now.upcast()],
            });
        }
        let parts = groups
            .into_iter()
            .map(|g| ui.list(vec![g]).upcast())
            .collect();
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    pub(super) fn sleep_after_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let now = crate::sleep::settings().after;
        page.append(&self.title_row(ui, &tr!(t, "shell-sleep-after")));
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for minutes in SLEEP_AFTER {
            let chosen = minutes == now;
            let b = ui.choice(
                &Choice {
                    name: self.sleep_after_words(minutes),
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    me.change_sleep(|s| s.after = minutes);
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    pub(super) fn sleep_screen_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let s = crate::sleep::settings();
        page.append(&self.title_row(ui, &tr!(t, "shell-sleep-screen")));

        // The choices, with the preview beside them when there is room.
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.set_hexpand(true);
        panel.set_valign(gtk4::Align::Start);
        let mut first: Option<gtk4::CheckButton> = None;
        for p in Picture::ALL {
            let chosen = p == s.picture;
            let note = match p {
                Picture::Page => tr!(t, "shell-sleep-picture-page-note"),
                // The file it came from, or that none is chosen yet.
                Picture::Photo => match (crate::sleep::photo_path(), photo_name()) {
                    (Some(_), Some(name)) => name,
                    (Some(_), None) => String::new(),
                    (None, _) => tr!(t, "shell-sleep-photo-none"),
                },
                _ => String::new(),
            };
            let b = ui.choice(
                &Choice {
                    name: self.picture_name(p),
                    note,
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            wrap_labels(&b);
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    me.change_sleep(|s| s.picture = p);
                    // With no picture yet, choosing one comes next.
                    if p == Picture::Photo && crate::sleep::photo_path().is_none() {
                        me.choose_photo();
                    }
                }
            });
            panel.append(&b);
        }
        top.append(&panel);
        let width = self.width.get();
        let preview_w = width * 3 / 10;
        if preview_w > ui.tokens.touch as i32 * 2 {
            let preview = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            preview.add_css_class("ki-group");
            preview.set_overflow(gtk4::Overflow::Hidden);
            preview.set_valign(gtk4::Align::Start);
            let pic = crate::sleep::picture(ui, t, &s, Why::Power, preview_w, preview_w * 4 / 3);
            pic.set_can_target(false);
            ui.decorative(&pic);
            preview.append(&pic);
            top.append(&preview);
        }

        // Extra information, each part with its own switch under the main one. The cover alone
        // has none.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let extra = self.sleep_switch(ui, &tr!(t, "shell-sleep-extra"), s.extra, |s, on| {
            s.extra = on;
        });
        if let Some(l) = extra.first_child() {
            l.add_css_class("ki-heading");
        }
        rows.push(extra.upcast());
        if s.extra {
            type Part = (&'static str, bool, fn(&mut SleepSettings, bool));
            let mut parts: Vec<Part> = vec![
                ("shell-sleep-extra-title", s.title, |s, on| s.title = on),
                ("shell-sleep-extra-wake", s.how_to_wake, |s, on| {
                    s.how_to_wake = on;
                }),
                ("shell-sleep-extra-battery", s.battery, |s, on| {
                    s.battery = on
                }),
                ("shell-sleep-extra-time", s.when, |s, on| s.when = on),
            ];
            // Only with a CrossPoint Sync server that syncs reading stats (D91).
            if crate::sleep::journal_offered() {
                parts.push(("shell-sleep-extra-journal", s.journal, |s, on| {
                    s.journal = on;
                }));
            }
            for (id, on, set) in parts {
                let name = match id {
                    "shell-sleep-extra-title" => tr!(t, "shell-sleep-extra-title"),
                    "shell-sleep-extra-wake" => tr!(t, "shell-sleep-extra-wake"),
                    "shell-sleep-extra-battery" => tr!(t, "shell-sleep-extra-battery"),
                    "shell-sleep-extra-journal" => tr!(t, "shell-sleep-extra-journal"),
                    _ => tr!(t, "shell-sleep-extra-time"),
                };
                let row = self.sleep_switch(ui, &name, on, set);
                if let Some(l) = row.first_child() {
                    l.set_margin_start(ui.tokens.gap as i32 * 2);
                }
                rows.push(row.upcast());
            }
        }
        let mut parts = vec![top.upcast()];
        // Another picture of the owner's own (D85).
        if s.picture == Picture::Photo {
            let words = if crate::sleep::photo_path().is_some() {
                tr!(t, "shell-sleep-photo-change")
            } else {
                tr!(t, "shell-sleep-photo-choose")
            };
            let other = ui.button(&words, false);
            let me = Rc::clone(self);
            other.connect_clicked(move |_| me.choose_photo());
            parts.push(other.upcast());
        }
        // How the picture fills the screen, for the choices that show one (D84, D85).
        if s.picture.is_fitted() {
            let names: Vec<String> = CoverFit::ALL
                .iter()
                .map(|f| match f {
                    CoverFit::Crop => tr!(t, "shell-sleep-fit-crop"),
                    CoverFit::Fit if s.picture == Picture::Photo => {
                        tr!(t, "shell-sleep-fit-fit-photo")
                    }
                    CoverFit::Fit => tr!(t, "shell-sleep-fit-fit"),
                    CoverFit::Stretch => tr!(t, "shell-sleep-fit-stretch"),
                    CoverFit::Original => tr!(t, "shell-sleep-fit-original"),
                })
                .collect();
            let at = CoverFit::ALL.iter().position(|f| *f == s.fit).unwrap_or(0);
            let me = Rc::clone(self);
            let pick = self.pick_one(
                ui,
                &names,
                at,
                self.width.get(),
                Rc::new(move |i| {
                    let fit = CoverFit::ALL.get(i).copied().unwrap_or_default();
                    me.change_sleep(|s| s.fit = fit);
                }),
            );
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
            let heading = if s.picture == Picture::Photo {
                tr!(t, "shell-sleep-fit-photo")
            } else {
                tr!(t, "shell-sleep-fit")
            };
            col.append(&self.para(ui, &heading));
            col.append(&pick);
            parts.push(col.upcast());
        }
        if s.picture != Picture::CoverAlone {
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows,
                }])
                .upcast(),
            );
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }
}

/// Let the words in `w` wrap rather than be cut short, beside the preview.
fn wrap_labels(w: &impl IsA<gtk4::Widget>) {
    let mut stack: Vec<gtk4::Widget> = vec![w.clone().upcast()];
    while let Some(w) = stack.pop() {
        if let Ok(l) = w.clone().downcast::<gtk4::Label>() {
            l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
            l.set_wrap(true);
            l.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            stack.push(x);
        }
    }
}

/// `shell.toml` key for the name of the file the owner's sleep picture came from.
const PHOTO_NAME_KEY: &str = "sleep_picture_name"; // text-check: not for people

fn photo_name() -> Option<String> {
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, PHOTO_NAME_KEY))
        .filter(|n| !n.is_empty())
}

/// Picture files inside `dir`, sorted by name.
pub(super) fn picture_files(dir: &Path) -> Vec<PathBuf> {
    const KINDS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff"];
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                && p.extension().is_some_and(|e| {
                    KINDS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str())
                })
        })
        .collect();
    out.sort_by_key(|p| {
        gtk4::glib::CollationKey::from(
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
                .as_str(),
        )
    });
    out
}
