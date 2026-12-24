// SPDX-License-Identifier: MIT OR Apache-2.0
//! The components of docs/10: button, icon button, tab, list row, cover tile, app tile, switch,
//! stepper, text field, page footer and progress text, plus the slider, tile and actions of quick
//! settings and the top bar.

use gtk4::prelude::*;
use koreink_text::tr;

use super::Ui;
use crate::theme::Control;

/// Icon height for icons inside controls: bold Phosphor icons are used up to 6 mm (docs/10).
const ICON_MM: f64 = 5.0;

/// One option on a Choice page.
#[derive(Debug, Clone)]
pub struct Choice {
    /// Name of the option.
    pub name: String,
    /// One line saying what it means, or empty.
    pub note: String,
}

/// A Home tab (docs/10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Books, the home page.
    Books,
    /// Library.
    Library,
    /// Catalog.
    Catalog,
    /// Apps.
    Apps,
    /// The settings icon at the end.
    Settings,
}

/// A quick settings tile.
#[derive(Debug, Clone, Copy)]
pub struct Tile {
    /// Which control.
    pub control: Control,
    /// On or off.
    pub on: bool,
}

fn label(text: &str, classes: &[&str]) -> gtk4::Label {
    let l = gtk4::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// A label that shortens with an ellipsis rather than widening its button.
fn centered(text: &str, classes: &[&str]) -> gtk4::Label {
    let l = label(text, classes);
    l.set_xalign(0.5);
    l
}

fn hbox(spacing: i32) -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Horizontal, spacing)
}

fn vbox(spacing: i32) -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Vertical, spacing)
}

impl Ui {
    /// Plain text.
    pub fn text_label(&self, text: &str) -> gtk4::Label {
        label(text, &[])
    }

    /// Text that wraps over several lines, such as an explanation.
    pub fn paragraph(&self, text: &str) -> gtk4::Label {
        let l = label(text, &[]);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        l.set_wrap(true);
        l.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        l
    }

    /// A heading above a group.
    pub fn heading(&self, text: &str) -> gtk4::Label {
        let l = label(text, &["ki-heading"]);
        l.set_accessible_role(gtk4::AccessibleRole::Heading);
        l
    }

    /// Progress as words, such as "Installing, 40%". No spinner (docs/10).
    pub fn progress(&self, text: &str) -> gtk4::Label {
        let l = label(text, &["ki-note"]);
        l.set_accessible_role(gtk4::AccessibleRole::Status);
        l
    }

    /// A button with words. `main` makes it the page's one bold main action.
    pub fn button(&self, text: &str, main: bool) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.set_child(Some(&centered(text, &[])));
        b.add_css_class("ki-button");
        if main {
            b.add_css_class("main");
        }
        self.named(&b, text);
        b
    }

    /// A button showing only an icon. `name` says what it does, such as "Back".
    pub fn icon_button(&self, icon: &str, name: &str) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.set_child(Some(&self.icon(icon, ICON_MM)));
        b.add_css_class("ki-icon-button");
        b.set_tooltip_text(Some(name));
        self.named(&b, name);
        b
    }

    /// The Home tabs: Books, Library, Catalog, Apps, and the settings icon at the end. `selected`
    /// counts from 0; 4 is Settings. When the names do not fit in `width` pixels, the tabs show
    /// their icons, with the name under the selected one (docs/10, "Page frame").
    pub fn home_tabs(&self, selected: usize, width: i32) -> gtk4::Box {
        let all = [
            Tab::Books,
            Tab::Library,
            Tab::Catalog,
            Tab::Apps,
            Tab::Settings,
        ];
        self.tabs(
            &all,
            all.get(selected).copied().unwrap_or(Tab::Books),
            width,
        )
        .0
    }

    /// The Home tabs in `shown`, in that order, with `selected` marked. Only tabs whose pages
    /// work are shown (docs/20). Returns the row and each tab's button, in order.
    pub fn tabs(&self, shown: &[Tab], selected: Tab, width: i32) -> (gtk4::Box, Vec<gtk4::Button>) {
        let t = &self.text;
        let row = hbox(0);
        row.add_css_class("ki-title-row");
        row.set_homogeneous(true);
        let named: Vec<(Tab, &str, String)> = shown
            .iter()
            .map(|&tab| {
                let (icon, name) = match tab {
                    Tab::Books => ("book-open", tr!(t, "shell-tab-books")),
                    Tab::Library => ("books", tr!(t, "shell-tab-library")),
                    Tab::Catalog => ("globe", tr!(t, "shell-tab-catalog")),
                    Tab::Apps => ("squares-four", tr!(t, "shell-tab-apps")),
                    Tab::Settings => ("gear-six", tr!(t, "shell-tab-settings")),
                };
                (tab, icon, name)
            })
            .collect();
        // Homogeneous: every tab is as wide as the widest name needs, the settings tab too.
        let pad = self.tokens.gap as i32 * 2 + self.tokens.border as i32;
        let widest = named
            .iter()
            .filter(|(tab, _, _)| *tab != Tab::Settings)
            .map(|(_, _, n)| self.text_width(n, self.tokens.text_title, true) + pad)
            .max()
            .unwrap_or(0);
        let count = i32::try_from(named.len()).unwrap_or(1).max(1);
        let icons_only = widest.max(self.tokens.touch as i32) * count > width;
        let mut buttons = Vec::new();
        for (tab, icon, name) in &named {
            let b = gtk4::Button::new();
            if *tab == Tab::Settings {
                b.set_child(Some(&self.icon(icon, ICON_MM)));
            } else if icons_only {
                let col = vbox(0);
                col.set_valign(gtk4::Align::Center);
                col.append(&self.icon(icon, ICON_MM));
                if *tab == selected {
                    col.append(&centered(name, &["ki-note"]));
                }
                b.set_child(Some(&col));
            } else {
                b.set_child(Some(&centered(name, &[])));
            }
            let b = self.tab(b, name, *tab == selected);
            row.append(&b);
            buttons.push(b);
        }
        (row, buttons)
    }

    /// Width in pixels of `text` in the interface font at `px` pixels.
    pub fn text_width(&self, text: &str, px: u32, bold: bool) -> i32 {
        let probe = gtk4::Label::new(None);
        let ctx = probe.pango_context();
        let mut font = ctx.font_description().unwrap_or_default();
        if let Some(f) = &self.tokens.font {
            font.set_family(f);
        }
        font.set_absolute_size(f64::from(px) * f64::from(gtk4::pango::SCALE));
        if bold {
            font.set_weight(gtk4::pango::Weight::Bold);
        }
        let layout = gtk4::pango::Layout::new(&ctx);
        layout.set_font_description(Some(&font));
        layout.set_text(text);
        layout.pixel_size().0
    }

    fn tab(&self, b: gtk4::Button, name: &str, selected: bool) -> gtk4::Button {
        b.add_css_class("ki-tab");
        if selected {
            b.add_css_class("selected");
        }
        b.update_state(&[gtk4::accessible::State::Selected(Some(selected))]);
        self.named(&b, name);
        b
    }

    /// The title row of a page below Home: back arrow and title, in one panel.
    pub fn title_row(&self, title: &str) -> gtk4::Box {
        let row = hbox(self.tokens.gap as i32);
        row.add_css_class("ki-title-row");
        let back = self.icon_button("caret-left", &tr!(self.text, "shell-back"));
        back.remove_css_class("ki-icon-button");
        back.add_css_class("ki-action");
        row.append(&back);
        let l = label(title, &[]);
        l.set_accessible_role(gtk4::AccessibleRole::Heading);
        row.append(&l);
        row
    }

    /// A row of choices where one is selected, such as file formats.
    pub fn segments(&self, names: &[String], selected: usize) -> gtk4::Box {
        let row = hbox(0);
        row.add_css_class("ki-segments");
        row.set_homogeneous(true);
        for (i, name) in names.iter().enumerate() {
            let b = gtk4::Button::new();
            b.set_child(Some(&centered(name, &[])));
            b.add_css_class("ki-segment");
            if i == selected {
                b.add_css_class("selected");
            }
            b.update_state(&[gtk4::accessible::State::Selected(Some(i == selected))]);
            self.named(&b, name);
            row.append(&b);
        }
        row
    }

    /// A list row: label, current value, then an arrow if it opens another page.
    pub fn row(&self, name: &str, value: &str, opens: bool) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-row");
        let inner = hbox(self.tokens.gap as i32);
        let n = label(name, &[]);
        n.set_hexpand(true);
        inner.append(&n);
        if !value.is_empty() {
            let v = label(value, &[]);
            v.set_xalign(1.0);
            inner.append(&v);
        }
        if opens {
            inner.append(&self.icon("caret-right", ICON_MM));
        }
        b.set_child(Some(&inner));
        self.named(&b, name);
        if !value.is_empty() {
            b.update_property(&[gtk4::accessible::Property::Description(value)]);
        }
        b
    }

    /// A row with a switch showing On and Off, the chosen word filled.
    pub fn switch_row(&self, name: &str, on: bool) -> gtk4::Box {
        let row = hbox(self.tokens.gap as i32);
        row.add_css_class("ki-row");
        let n = label(name, &[]);
        n.set_hexpand(true);
        row.append(&n);
        row.append(&self.switch(name, on));
        row
    }

    /// The switch alone: the words On and Off side by side, the chosen one filled.
    pub fn switch(&self, name: &str, on: bool) -> gtk4::ToggleButton {
        let b = gtk4::ToggleButton::new();
        b.add_css_class("ki-switch");
        b.add_css_class("ki-button");
        let parts = hbox(0);
        let on_part = label(&tr!(self.text, "shell-on"), &[]);
        let off_part = label(&tr!(self.text, "shell-off"), &[]);
        parts.append(&on_part);
        parts.append(&off_part);
        let show = move |on: bool| {
            let (yes, no) = if on {
                (&on_part, &off_part)
            } else {
                (&off_part, &on_part)
            };
            yes.set_css_classes(&["ki-switch-part", "selected"]);
            no.set_css_classes(&["ki-switch-part"]);
        };
        show(on);
        b.set_active(on);
        b.connect_toggled(move |b| show(b.is_active()));
        b.set_child(Some(&parts));
        self.named(&b, name);
        b
    }

    /// A slider row with icon, name, slider and percent. For front light and warmth only.
    pub fn slider_row(&self, icon: &str, name: &str, percent: u8) -> gtk4::Box {
        let row = hbox(self.tokens.gap as i32);
        row.add_css_class("ki-row");
        row.append(&self.icon(icon, ICON_MM));
        let n = label(name, &[]);
        n.set_width_chars(10);
        row.append(&n);
        let s = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 1.0);
        s.add_css_class("ki-slider");
        s.set_value(f64::from(percent));
        s.set_hexpand(true);
        s.set_draw_value(false);
        self.named(&s, name);
        row.append(&s);
        let v = label(&tr!(self.text, "shell-percent", value = percent), &[]);
        v.set_xalign(1.0);
        v.set_width_chars(4);
        row.append(&v);
        row
    }

    /// A stepper row: name, minus, value, plus.
    pub fn stepper_row(&self, name: &str, value: &str) -> gtk4::Box {
        let row = hbox(self.tokens.gap as i32);
        row.add_css_class("ki-row");
        let n = label(name, &[]);
        n.set_hexpand(true);
        row.append(&n);
        let stepper = hbox(self.tokens.gap as i32);
        stepper.add_css_class("ki-stepper");
        // Both from the icon set, so minus and plus have the same weight.
        let less = self.icon_button("minus", &tr!(self.text, "shell-less", name = name));
        let more = self.icon_button("plus", &tr!(self.text, "shell-more", name = name));
        let v = label(value, &[]);
        v.set_accessible_role(gtk4::AccessibleRole::Status);
        // Room for a short value such as 20%, centered, so steppers in rows one under another
        // line up whatever their values; a longer value still gets the room it needs.
        v.set_width_chars(4);
        v.set_xalign(0.5);
        stepper.append(&less);
        stepper.append(&v);
        stepper.append(&more);
        row.append(&stepper);
        row
    }

    /// A text field with its name above it.
    pub fn text_field(&self, name: &str, hint: &str) -> gtk4::Box {
        let col = vbox(self.tokens.gap as i32 / 2);
        col.append(&label(name, &[]));
        let e = gtk4::Entry::new();
        e.add_css_class("ki-field");
        e.set_placeholder_text(Some(hint));
        self.named(&e, name);
        col.append(&e);
        col
    }

    /// One option on a Choice page, with a radio mark. Options made with the same `group` are
    /// one choice.
    pub fn choice(
        &self,
        option: &Choice,
        selected: bool,
        group: Option<&gtk4::CheckButton>,
    ) -> gtk4::CheckButton {
        let b = gtk4::CheckButton::new();
        b.add_css_class("ki-choice");
        if selected {
            b.add_css_class("chosen");
        }
        let inner = hbox(self.tokens.gap as i32 * 2);
        let mark = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        mark.set_css_classes(if selected {
            &["ki-radio", "selected"]
        } else {
            &["ki-radio"]
        });
        mark.set_valign(gtk4::Align::Center);
        self.decorative(&mark);
        inner.append(&mark);
        let words = vbox(0);
        words.append(&label(&option.name, &["ki-choice-name"]));
        if !option.note.is_empty() {
            words.append(&label(&option.note, &[]));
        }
        inner.append(&words);
        b.set_child(Some(&inner));
        b.set_group(group);
        b.set_active(selected);
        self.named(&b, &option.name);
        if !option.note.is_empty() {
            b.update_property(&[gtk4::accessible::Property::Description(&option.note)]);
        }
        b
    }

    /// A quick settings tile: icon, name and the word On or Off. On is shaded and bold.
    pub fn tile(&self, tile: Tile) -> gtk4::ToggleButton {
        let t = &self.text;
        let (icon, name) = match tile.control {
            Control::Wifi => (
                if tile.on { "wifi-high" } else { "wifi-slash" },
                tr!(t, "shell-tile-wifi"),
            ),
            Control::Bluetooth => (
                if tile.on {
                    "bluetooth"
                } else {
                    "bluetooth-slash"
                },
                tr!(t, "shell-tile-bluetooth"),
            ),
            Control::Airplane => (
                if tile.on { "airplane-fill" } else { "airplane" },
                tr!(t, "shell-tile-airplane"),
            ),
            Control::Color => ("palette", tr!(t, "shell-tile-color")),
            Control::Dark => ("circle-half-fill", tr!(t, "shell-tile-dark")),
            Control::Fast => ("lightning", tr!(t, "shell-tile-fast")),
            Control::FrontLight => ("sun", tr!(t, "shell-front-light")),
            Control::Warmth => ("sun-horizon", tr!(t, "shell-warmth")),
        };
        let b = gtk4::ToggleButton::new();
        b.add_css_class("ki-tile");
        b.add_css_class(tile.control.name());
        if tile.on {
            b.add_css_class("on");
        }
        let inner = hbox(self.tokens.gap as i32);
        inner.append(&self.icon(icon, 7.0));
        let words = vbox(0);
        words.set_valign(gtk4::Align::Center);
        let state = if tile.on {
            tr!(t, "shell-on")
        } else {
            tr!(t, "shell-off")
        };
        words.append(&label(&name, &["ki-tile-name"]));
        words.append(&label(&state, &[]));
        inner.append(&words);
        b.set_child(Some(&inner));
        b.set_active(tile.on);
        self.named(&b, &name);
        b
    }

    /// A quick settings action: icon and name, without a box.
    pub fn action(&self, icon: &str, name: &str) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-action");
        let inner = hbox(self.tokens.gap as i32);
        inner.set_halign(gtk4::Align::Center);
        inner.append(&self.icon(icon, ICON_MM));
        inner.append(&label(name, &[]));
        b.set_child(Some(&inner));
        self.named(&b, name);
        b
    }

    /// An app tile: icon in a box, name below. `caption` replaces the name while something
    /// happens, such as "Installing, 40%".
    pub fn app_tile(&self, icon: &str, name: &str, caption: Option<&str>) -> gtk4::Button {
        self.app_tile_with(self.icon(icon, 10.0), name, caption)
    }

    /// An app tile with the app's own icon (docs/08), or a plain one when the icon theme has
    /// none. Colored icons are never inverted.
    pub fn app_tile_for(&self, icon: Option<&gtk4::gio::Icon>, name: &str) -> gtk4::Button {
        let theme = gtk4::gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
        let image = match (icon, theme) {
            (Some(i), Some(theme)) if theme.has_gicon(i) => {
                let image = gtk4::Image::from_gicon(i);
                image.set_pixel_size(self.px(10.0));
                self.decorative(&image);
                image
            }
            _ => self.icon("squares-four", 10.0),
        };
        self.app_tile_with(image, name, None)
    }

    fn app_tile_with(&self, i: gtk4::Image, name: &str, caption: Option<&str>) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-app");
        let col = vbox(self.tokens.gap as i32);
        let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        frame.add_css_class("ki-app-icon");
        frame.set_halign(gtk4::Align::Center);
        i.set_vexpand(true);
        // Stops the icon's expanding from stretching the grid's rows.
        frame.set_vexpand(false);
        frame.set_valign(gtk4::Align::Start);
        frame.append(&i);
        col.append(&frame);
        let shown = caption.unwrap_or(name);
        let l = label(shown, &[]);
        l.set_xalign(0.5);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        col.append(&l);
        b.set_child(Some(&col));
        self.named(&b, name);
        if let Some(c) = caption {
            b.update_property(&[gtk4::accessible::Property::Description(c)]);
        }
        b
    }

    /// A cover tile. A book with no cover gets its title and author drawn in a bordered box
    /// (docs/10). `caption` shows the title under the cover, as in grids; `width` is in pixels,
    /// from [`Ui::grid_cell`] in grids. Its name is the title and author.
    pub fn cover_tile(&self, title: &str, author: &str, caption: bool, width: i32) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-app");
        b.add_css_class("ki-cover");
        let col = vbox(self.tokens.gap as i32 / 2);
        let art = vbox(0);
        art.add_css_class("ki-cover-art");
        let t = label(title, &["ki-heading"]);
        // Wraps, then shortens after four lines, so a long word never widens the grid.
        t.set_wrap(true);
        t.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        t.set_lines(4);
        t.set_vexpand(true);
        t.set_valign(gtk4::Align::Start);
        art.append(&t);
        art.append(&label(author, &["ki-note"]));
        // Covers keep the shape of a book. Sized here: GtkAspectFrame aborts with wrapped text
        // inside on GTK 4.24.
        // The request leaves out the box's own border and padding, so take them off first.
        let inside = (width - 2 * (self.tokens.gap + self.tokens.border) as i32).max(1);
        art.set_size_request(inside, width * 4 / 3);
        col.append(&art);
        if caption {
            col.append(&label(title, &[]));
        }
        b.set_child(Some(&col));
        self.named(
            &b,
            &tr!(self.text, "shell-book-by", title = title, author = author),
        );
        b
    }

    /// The top bar: time on one side, state icons and battery on the other. Tapping it opens
    /// quick settings (docs/10, "Top bar settings"). Parts given as `None` or left out of
    /// `icons` are not shown; the bar keeps its height.
    pub fn bar(
        &self,
        time: Option<&str>,
        icons: &[&str],
        battery: Option<u8>,
        open: bool,
    ) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-bar");
        let row = gtk4::CenterBox::new();
        if let Some(time) = time {
            row.set_start_widget(Some(&label(time, &[])));
        }
        let end = hbox(self.tokens.gap as i32 * 2);
        for i in icons {
            end.append(&self.icon(i, 4.0));
        }
        if let Some(battery) = battery {
            end.append(&label(
                &tr!(self.text, "shell-percent", value = battery),
                &[],
            ));
        }
        end.append(&self.icon(if open { "caret-up" } else { "caret-down" }, 4.0));
        row.set_end_widget(Some(&end));
        b.set_child(Some(&row));
        self.named(&b, &tr!(self.text, "shell-quick-settings"));
        b
    }
}
