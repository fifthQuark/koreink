// SPDX-License-Identifier: MIT OR Apache-2.0
//! The components of docs/10: button, icon button, tab, list row, cover tile, app tile, switch,
//! stepper, text field, page footer and progress text, plus the slider, tile and actions of quick
//! settings and the top bar.

use gtk4::prelude::*;
use koreink_text::tr;

use super::Ui;
use crate::theme::Control;

/// Icon height for icons inside controls: bold Phosphor icons are used up to 6 mm (docs/10).
pub const ICON_MM: f64 = 5.0;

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
    /// In Reading mode, a lock with the word Unlock in the settings icon's place (docs/18).
    Unlock,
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

/// The title under a cover. It asks for no more width than the cover, so a long title is
/// shortened at the cover's edge and never widens the cover's column past the cover.
fn cover_caption(title: &str) -> gtk4::Label {
    let l = label(title, &[]);
    l.set_max_width_chars(1);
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

/// The text field that has the cursor in the window of `w`, if any.
pub fn typing_in(w: &impl IsA<gtk4::Widget>) -> Option<gtk4::Entry> {
    w.root().and_then(|r| r.focus()).and_then(|f| entry_of(&f))
}

/// The text field `w` is part of: the field itself or the text inside it.
pub fn entry_of(w: &gtk4::Widget) -> Option<gtk4::Entry> {
    w.clone()
        .downcast::<gtk4::Entry>()
        .ok()
        .or_else(|| w.ancestor(gtk4::Entry::static_type()).and_downcast())
}

/// Put the cursor in `e`, at the end, unless it is there already.
fn put_cursor(e: &gtk4::Entry) {
    if typing_in(e).as_ref() != Some(e) {
        e.grab_focus_without_selecting();
        e.set_position(-1);
    }
}

/// Enter in `e`: the cursor goes to the next text field shown in the window. After the last
/// one, the cursor leaves and the keyboard goes away, so the page shows whole again.
fn next_field(e: &gtk4::Entry) {
    let Some(root) = e.root() else {
        return;
    };
    let mut fields = Vec::new();
    shown_fields(root.upcast_ref(), &mut fields);
    let next = fields
        .iter()
        .position(|f| f == e)
        .and_then(|i| fields.get(i + 1));
    match next {
        Some(n) => {
            n.grab_focus_without_selecting();
            n.set_position(-1);
        }
        None => {
            root.set_focus(None::<&gtk4::Widget>);
            crate::osk::hide();
        }
    }
}

/// Text fields under `w` that can take typing, in the order they are shown.
fn shown_fields(w: &gtk4::Widget, out: &mut Vec<gtk4::Entry>) {
    if let Some(e) = w.downcast_ref::<gtk4::Entry>() {
        if e.is_mapped() && e.is_sensitive() && e.is_editable() {
            out.push(e.clone());
        }
        return;
    }
    let mut c = w.first_child();
    while let Some(child) = c {
        shown_fields(&child, out);
        c = child.next_sibling();
    }
}

fn vbox(spacing: i32) -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Vertical, spacing)
}

/// How wide the battery drawn with its charge inside is, in millimetres (Top Bar's Both).
const BADGE_MM: f64 = 7.0;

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
        // The selected tab's underline and the pressed shade stay inside the rounded corners.
        row.set_overflow(gtk4::Overflow::Hidden);
        let named: Vec<(Tab, &str, String)> = shown
            .iter()
            .map(|&tab| {
                let (icon, name) = match tab {
                    Tab::Books => ("book-open", tr!(t, "shell-tab-books")),
                    Tab::Library => ("books", tr!(t, "shell-tab-library")),
                    Tab::Catalog => ("globe", tr!(t, "shell-tab-catalog")),
                    Tab::Apps => ("squares-four", tr!(t, "shell-tab-apps")),
                    Tab::Settings => ("gear-six", tr!(t, "shell-tab-settings")),
                    Tab::Unlock => ("lock-simple", tr!(t, "shell-tab-unlock")),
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
        let touch = self.tokens.touch as i32;
        let same = widest.max(touch) * count <= width;
        // When equal tabs do not fit but each name at its own width does, as with a long name
        // in one language, the tabs share the row by their names instead of turning into icons.
        let total: i32 = named
            .iter()
            .map(|(tab, _, n)| {
                if *tab == Tab::Settings {
                    touch
                } else {
                    (self.text_width(n, self.tokens.text_title, true) + pad).max(touch)
                }
            })
            .sum();
        let icons_only = !same && total > width;
        if !same && !icons_only {
            row.set_homogeneous(false);
        }
        let mut buttons = Vec::new();
        for (tab, icon, name) in &named {
            let b = gtk4::Button::new();
            if *tab == Tab::Settings {
                b.set_child(Some(&self.icon(icon, ICON_MM)));
            } else if *tab == Tab::Unlock && !icons_only {
                // The lock and the word, as in the design's ReadingHome.
                let r = hbox(self.tokens.gap as i32);
                r.set_halign(gtk4::Align::Center);
                r.append(&self.icon(icon, ICON_MM));
                r.append(&centered(name, &[]));
                b.set_child(Some(&r));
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
            b.set_hexpand(true);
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
        row.set_overflow(gtk4::Overflow::Hidden);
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
        // The chosen part's fill stays inside the rounded corners.
        row.set_overflow(gtk4::Overflow::Hidden);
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
        b.set_overflow(gtk4::Overflow::Hidden);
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

    /// [`Ui::slider_row`] that calls `changed` with the new percent as the finger moves, and
    /// keeps its number beside it up to date.
    pub fn live_slider_row(
        &self,
        icon: &str,
        name: &str,
        percent: u8,
        changed: impl Fn(u8) + 'static,
    ) -> gtk4::Box {
        let row = self.slider_row(icon, name, percent);
        let mut scale = None;
        let mut value = None;
        let mut c = row.first_child();
        while let Some(w) = c {
            if let Some(s) = w.downcast_ref::<gtk4::Scale>() {
                scale = Some(s.clone());
            } else if let Some(l) = w.downcast_ref::<gtk4::Label>() {
                value = Some(l.clone());
            }
            c = w.next_sibling();
        }
        if let Some(s) = scale {
            let text = self.text.clone();
            s.connect_value_changed(move |s| {
                // The range is 0 to 100.
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "0 to 100"
                )]
                let p = s.value().round().clamp(0.0, 100.0) as u8;
                if let Some(v) = &value {
                    v.set_text(&tr!(text, "shell-percent", value = p));
                }
                changed(p);
            });
        }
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
        let e = self.field();
        e.set_placeholder_text(Some(hint));
        self.named(&e, name);
        col.append(&e);
        col
    }

    /// A text field. A finger tap anywhere on it puts the cursor in it, at the end of what is
    /// already typed, so the keyboard opens without aiming at the text inside. Enter moves to
    /// the next field on the page; on the last one it puts the keyboard away (docs/15).
    pub fn field(&self) -> gtk4::Entry {
        let e = gtk4::Entry::new();
        e.add_css_class("ki-field");
        let tap = gtk4::GestureClick::new();
        // Any button and touch, and before the text inside sees it, so the field never misses
        // a tap that lands on its frame or its empty part.
        tap.set_button(0);
        tap.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = e.downgrade();
        tap.connect_released(move |_, _, _, _| {
            if let Some(e) = weak.upgrade() {
                put_cursor(&e);
            }
        });
        e.add_controller(tap);
        // Connected first, so a page's own action on Enter (a search) still comes after it.
        e.connect_activate(next_field);
        e
    }

    /// Make `e` a password field: what is typed is hidden, and an eye at its end shows it and
    /// hides it again (the owner, 2026-12-25).
    pub fn password(&self, e: &gtk4::Entry) {
        let t = self.text.clone();
        e.set_visibility(false);
        e.set_input_purpose(gtk4::InputPurpose::Password);
        let mark = move |e: &gtk4::Entry| {
            let (icon, words) = if gtk4::prelude::EntryExt::is_visible(e) {
                ("ki-eye-slash-symbolic", tr!(t, "shell-password-hide")) // text-check: not for people (an icon name)
            } else {
                ("ki-eye-symbolic", tr!(t, "shell-password-show")) // text-check: not for people (an icon name)
            };
            e.set_secondary_icon_name(Some(icon));
            e.set_secondary_icon_tooltip_text(Some(&words));
        };
        mark(e);
        e.set_secondary_icon_activatable(true);
        e.connect_icon_press(move |e, at| {
            if at == gtk4::EntryIconPosition::Secondary {
                e.set_visibility(!gtk4::prelude::EntryExt::is_visible(e));
                mark(e);
            }
        });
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
        words.set_valign(gtk4::Align::Center);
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

    /// One option on a Choice page with its note at the end of the line rather than under it, for
    /// short lists that must fit with more below them, as on Sort and filter.
    pub fn choice_beside(
        &self,
        option: &Choice,
        selected: bool,
        group: Option<&gtk4::CheckButton>,
    ) -> gtk4::CheckButton {
        let b = self.choice(
            &Choice {
                name: option.name.clone(),
                note: String::new(),
            },
            selected,
            group,
        );
        if !option.note.is_empty()
            && let Some(inner) = b.child().and_then(|c| c.downcast::<gtk4::Box>().ok())
        {
            if let Some(words) = inner.last_child() {
                words.set_hexpand(true);
            }
            let n = label(&option.note, &["ki-note"]);
            n.set_xalign(1.0);
            n.set_valign(gtk4::Align::Center);
            inner.append(&n);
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
        b.set_overflow(gtk4::Overflow::Hidden);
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
        // Neither line asks for more width than the cover, which is set below: otherwise a long
        // title widens the drawn cover past a picture cover's width.
        t.set_max_width_chars(1);
        art.append(&t);
        let a = label(author, &["ki-note"]);
        a.set_max_width_chars(1);
        art.append(&a);
        // Covers keep the shape of a book. Sized here: GtkAspectFrame aborts with wrapped text
        // inside on GTK 4.24.
        // The request is the whole box, border included, and a picture cover is drawn to the same
        // size (see `book_cover`), so the two kinds line up exactly.
        art.set_size_request(width.max(1), width * 4 / 3);
        col.append(&art);
        if caption {
            col.append(&cover_caption(title));
        }
        b.set_child(Some(&col));
        self.named(
            &b,
            &tr!(self.text, "shell-book-by", title = title, author = author),
        );
        b
    }

    /// A book's cover as a button: the picture at `picture` when it can be shown, otherwise the
    /// drawn tile of [`Ui::cover_tile`]. Covers are never recolored, also in dark mode (docs/11).
    /// `caption` shows the title under it; `width` is in pixels and the height follows the book
    /// shape. Its name is the title and author.
    pub fn book_cover(
        &self,
        picture: Option<&std::path::Path>,
        title: &str,
        author: &str,
        caption: bool,
        width: i32,
    ) -> gtk4::Button {
        // The picture sits inside its border, so the whole cover, border included, is `width`
        // wide: as large as a drawn cover of the same width.
        let edge = 2 * self.tokens.border as i32;
        let Some(texture) = picture
            .and_then(|p| gtk4::gdk::Texture::from_filename(p).ok())
            .and_then(|t| scaled_cover(&t, (width - edge).max(1), (width * 4 / 3 - edge).max(1)))
        else {
            return self.cover_tile(title, author, caption, width);
        };
        let b = gtk4::Button::new();
        b.add_css_class("ki-app");
        b.add_css_class("ki-cover");
        let col = vbox(self.tokens.gap as i32 / 2);
        let pic = gtk4::Picture::for_paintable(&texture);
        pic.set_content_fit(gtk4::ContentFit::Fill);
        pic.add_css_class("ki-cover-picture");
        pic.set_overflow(gtk4::Overflow::Hidden);
        pic.set_halign(gtk4::Align::Start);
        self.decorative(&pic);
        col.append(&pic);
        if caption {
            col.append(&cover_caption(title));
        }
        b.set_child(Some(&col));
        self.named(
            &b,
            &tr!(self.text, "shell-book-by", title = title, author = author),
        );
        b
    }

    /// One cover, `width` pixels wide, as a picture and not a button: the book's own cover, or
    /// an empty bordered box. For a row that is itself the button, such as Continue Reading.
    pub fn cover(&self, picture: Option<&std::path::Path>, width: i32) -> gtk4::Widget {
        let height = width * 4 / 3;
        let w: gtk4::Widget = match picture
            .and_then(|p| gtk4::gdk::Texture::from_filename(p).ok())
            .and_then(|t| scaled_cover(&t, width, height))
        {
            Some(t) => {
                let p = gtk4::Picture::for_paintable(&t);
                p.set_content_fit(gtk4::ContentFit::Fill);
                p.add_css_class("ki-cover-picture");
                p.set_overflow(gtk4::Overflow::Hidden);
                p.upcast()
            }
            None => {
                let b = vbox(0);
                b.add_css_class("ki-cover-art");
                b.add_css_class("ki-cover-small");
                b.upcast()
            }
        };
        w.set_size_request(width, height);
        w.set_halign(gtk4::Align::Start);
        w.set_valign(gtk4::Align::Start);
        self.decorative(&w);
        w
    }

    /// Up to two small covers, the second peeking out behind the first, for a row that stands for
    /// several books, such as a series. `width` is one cover's width in pixels.
    pub fn cover_stack(&self, pictures: &[Option<&std::path::Path>], width: i32) -> gtk4::Widget {
        let height = width * 4 / 3;
        let shift = width / 4;
        let small = |picture: Option<&std::path::Path>| -> gtk4::Widget {
            let w: gtk4::Widget = match picture
                .and_then(|p| gtk4::gdk::Texture::from_filename(p).ok())
                .and_then(|t| scaled_cover(&t, width, height))
            {
                Some(t) => {
                    let p = gtk4::Picture::for_paintable(&t);
                    p.set_content_fit(gtk4::ContentFit::Fill);
                    p.add_css_class("ki-cover-picture");
                    p.set_overflow(gtk4::Overflow::Hidden);
                    p.upcast()
                }
                None => {
                    let b = vbox(0);
                    b.add_css_class("ki-cover-art");
                    b.add_css_class("ki-cover-small");
                    b.upcast()
                }
            };
            w.set_size_request(width, height);
            w.set_halign(gtk4::Align::Start);
            w.set_valign(gtk4::Align::Start);
            w
        };
        // The one behind is pushed toward the end, then the first is laid over it.
        let shown: Vec<Option<&std::path::Path>> = pictures.iter().take(2).copied().collect();
        let base = vbox(0);
        base.set_size_request(width + shift, height);
        let o = gtk4::Overlay::new();
        o.set_child(Some(&base));
        if shown.len() > 1 {
            let back = small(shown[1]);
            back.set_margin_start(shift);
            o.add_overlay(&back);
        }
        if let Some(first) = shown.first() {
            o.add_overlay(&small(*first));
        }
        self.decorative(&o);
        o.upcast()
    }

    /// A list row for a group or a book: an optional number, a picture, a bold name with a line
    /// under it, a value at the end and an arrow. Named by its name and line.
    pub fn group_row(
        &self,
        number: Option<&str>,
        picture: &gtk4::Widget,
        name: &str,
        line: &str,
        value: &str,
    ) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-row");
        let inner = hbox(self.tokens.gap as i32 * 2);
        if let Some(n) = number {
            let l = label(n, &["ki-big-title"]);
            l.set_width_chars(2);
            l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
            inner.append(&l);
        }
        picture.set_valign(gtk4::Align::Center);
        picture.set_margin_top(self.tokens.gap as i32);
        picture.set_margin_bottom(self.tokens.gap as i32);
        inner.append(picture);
        let words = vbox(0);
        words.set_hexpand(true);
        words.set_valign(gtk4::Align::Center);
        words.append(&label(name, &["ki-heading"]));
        if !line.is_empty() {
            words.append(&label(line, &[]));
        }
        inner.append(&words);
        if !value.is_empty() {
            let v = label(value, &[]);
            v.set_ellipsize(gtk4::pango::EllipsizeMode::None);
            inner.append(&v);
        }
        inner.append(&self.icon("caret-right", ICON_MM));
        b.set_child(Some(&inner));
        let full = if line.is_empty() {
            name.to_owned()
        } else {
            format!("{name}, {line}")
        }; // text-check: not for people (joins two shown texts)
        self.named(&b, &full);
        if !value.is_empty() {
            b.update_property(&[gtk4::accessible::Property::Description(value)]);
        }
        b
    }

    /// A row with a square tick box, for choosing several, such as a book's collections.
    pub fn check_row(&self, name: &str, value: &str, on: bool) -> gtk4::ToggleButton {
        let b = gtk4::ToggleButton::new();
        b.add_css_class("ki-row");
        b.add_css_class("ki-check-row");
        let inner = hbox(self.tokens.gap as i32 * 2);
        let mark = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        mark.set_css_classes(if on {
            &["ki-check", "selected"]
        } else {
            &["ki-check"]
        });
        mark.set_valign(gtk4::Align::Center);
        if on {
            let tick = self.icon("check", ICON_MM * 0.8);
            tick.set_halign(gtk4::Align::Center);
            mark.append(&tick);
        }
        self.decorative(&mark);
        inner.append(&mark);
        let n = label(name, &[]);
        n.set_hexpand(true);
        inner.append(&n);
        if !value.is_empty() {
            inner.append(&label(value, &["ki-note"]));
        }
        b.set_child(Some(&inner));
        b.set_active(on);
        let ui = self.clone();
        b.connect_toggled(move |b| {
            let on = b.is_active();
            mark.set_css_classes(if on {
                &["ki-check", "selected"]
            } else {
                &["ki-check"]
            });
            while let Some(c) = mark.first_child() {
                mark.remove(&c);
            }
            if on {
                let tick = ui.icon("check", ICON_MM * 0.8);
                tick.set_halign(gtk4::Align::Center);
                mark.append(&tick);
            }
        });
        self.named(&b, name);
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
        self.bar_with(time, icons, battery, None, open)
    }

    /// The top bar, with `badge` drawn as a battery with the number inside (Top Bar's Icon and
    /// Percent).
    pub fn bar_with(
        &self,
        time: Option<&str>,
        icons: &[&str],
        battery: Option<u8>,
        badge: Option<u8>,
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
        if let Some(charge) = badge {
            // Phosphor's empty battery, with the charge written in its body. In the icon's 256
            // units the body's inside runs from 24 to 200 across; the tip is to the right.
            let size = self.px(BADGE_MM);
            let shape = gtk4::Overlay::new();
            shape.set_valign(gtk4::Align::Center);
            shape.set_child(Some(&self.icon("battery-empty", BADGE_MM)));
            let body = label(&charge.to_string(), &["ki-battery-badge"]);
            body.set_halign(gtk4::Align::Start);
            body.set_valign(gtk4::Align::Center);
            body.set_margin_start(size * 24 / 256);
            body.set_width_chars(-1);
            body.set_size_request(size * 176 / 256, -1);
            body.set_xalign(0.5);
            // Letters a little over a third of the icon's height; smaller for "100" to fit.
            let part = if charge >= 100 { 30 } else { 38 };
            let attrs = gtk4::pango::AttrList::new();
            attrs.insert(gtk4::pango::AttrSize::new_size_absolute(
                size * part / 100 * gtk4::pango::SCALE,
            ));
            body.set_attributes(Some(&attrs));
            shape.add_overlay(&body);
            // Drawn the same way in either direction, as battery icons are.
            shape.set_direction(gtk4::TextDirection::Ltr);
            body.set_direction(gtk4::TextDirection::Ltr);
            self.named(&shape, &tr!(self.text, "shell-percent", value = charge));
            end.append(&shape);
        }
        end.append(&self.icon(if open { "caret-up" } else { "caret-down" }, 4.0));
        row.set_end_widget(Some(&end));
        b.set_child(Some(&row));
        self.named(&b, &tr!(self.text, "shell-quick-settings"));
        b
    }
}

/// `texture` made exactly `width` by `height` pixels: scaled to cover the box, centered and cut,
/// with each new pixel the average of the pixels under it, so text on covers stays readable.
fn scaled_cover(
    texture: &gtk4::gdk::Texture,
    width: i32,
    height: i32,
) -> Option<gtk4::gdk::MemoryTexture> {
    let (sw, sh) = (
        usize::try_from(texture.width()).ok()?,
        usize::try_from(texture.height()).ok()?,
    );
    let (dw, dh) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return None;
    }
    let mut src = vec![0u8; sw * sh * 4];
    texture.download(&mut src, sw * 4);
    let out = cover_crop(&src, sw, sh, dw, dh);
    let bytes = gtk4::glib::Bytes::from_owned(out);
    Some(gtk4::gdk::MemoryTexture::new(
        width,
        height,
        gtk4::gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &bytes,
        dw * 4,
    ))
}

/// Scale 4-byte pixels `src` (`sw` by `sh`) to cover `dw` by `dh`, centered, by averaging.
pub fn cover_crop(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    // The part of the source that is shown, in source pixels, with the box's shape.
    let (cw, ch) = if sw * dh > sh * dw {
        (sh * dw / dh, sh)
    } else {
        (sw, sw * dh / dw)
    };
    let (cw, ch) = (cw.max(1), ch.max(1));
    let (x0, y0) = ((sw - cw) / 2, (sh - ch) / 2);
    let mut out = vec![0u8; dw * dh * 4];
    for y in 0..dh {
        let ya = y0 + y * ch / dh;
        let yb = (y0 + (y + 1) * ch / dh).max(ya + 1).min(sh);
        for x in 0..dw {
            let xa = x0 + x * cw / dw;
            let xb = (x0 + (x + 1) * cw / dw).max(xa + 1).min(sw);
            let mut sum = [0u32; 4];
            for sy in ya..yb {
                let row = &src[(sy * sw + xa) * 4..(sy * sw + xb) * 4];
                for px in row.as_chunks::<4>().0 {
                    for (s, v) in sum.iter_mut().zip(px) {
                        *s += u32::from(*v);
                    }
                }
            }
            let n = u32::try_from((yb - ya) * (xb - xa)).unwrap_or(1).max(1);
            let at = (y * dw + x) * 4;
            for (o, s) in out[at..at + 4].iter_mut().zip(sum) {
                *o = u8::try_from(s / n).unwrap_or(u8::MAX);
            }
        }
    }
    out
}

#[cfg(test)]
mod cover_tests {
    use super::cover_crop;

    #[test]
    fn crops_the_middle_and_averages() {
        // 4 by 2, left half black, right half white, shown in a 1 by 1 box: the middle 2 by 2.
        let mut src = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                let v = if x < 2 { 0 } else { 255 };
                src.extend_from_slice(&[v, v, v, 255]);
            }
        }
        assert_eq!(cover_crop(&src, 4, 2, 1, 1), vec![127, 127, 127, 255]);
        // The same in a 2 by 1 box keeps both halves.
        assert_eq!(
            cover_crop(&src, 4, 2, 2, 1),
            vec![0, 0, 0, 255, 255, 255, 255, 255]
        );
        // Growing a picture repeats its pixels.
        assert_eq!(
            cover_crop(&[9, 9, 9, 255], 1, 1, 2, 2),
            [9, 9, 9, 255].repeat(4)
        );
    }
}
