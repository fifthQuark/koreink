// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Pen (docs/06 "Test and calibrate", D95; designs `Pen` and `PenCalibrate`): an area
//! to draw in with live values, Calibrate Position, Pressure, Ignore Hand While Writing and Side
//! Button. Choices are saved in `~/.config/koreink/pen.toml`, which the compositor reads again
//! after each change; the compositor applies them, so they reach every app.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use serde_json::{Value, json};

use super::{Screen, SettingsTab};
use crate::control::PenState;
use crate::ui::{Choice, Group, Ui};

/// Live values change on screen at most this often (docs/06: 5 times a second).
const VALUES_EVERY: Duration = Duration::from_millis(200);
/// Strokes kept on the test area.
const MAX_STROKES: usize = 200;
/// Points kept in one stroke.
const MAX_POINTS: usize = 4000;
/// The crosses, as parts of the screen's width and height: near each corner, then the center
/// (design `PenCalibrate`).
const CROSSES: [(f64, f64); 5] = [
    (0.1, 0.075),
    (0.9, 0.075),
    (0.9, 0.925),
    (0.1, 0.925),
    (0.5, 0.5),
];

/// The pen choices kept in `pen.toml` (the compositor reads the same file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Choices {
    /// `soft`, `normal` or `firm`.
    pressure: String,
    /// `erase`, `right-click` or `nothing`.
    side_button: String,
    ignore_hand: bool,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            pressure: "normal".into(),   // text-check: not for people (a file value)
            side_button: "erase".into(), // text-check: not for people (a file value)
            ignore_hand: true,
        }
    }
}

/// Pressure choices, as saved.
const PRESSURES: [&str; 3] = ["soft", "normal", "firm"]; // text-check: not for people (file values)
/// Side button choices, as saved.
const SIDE_BUTTONS: [&str; 3] = ["erase", "right-click", "nothing"]; // text-check: not for people (file values)

/// The file the compositor reads.
fn file() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("pen.toml")))
}

fn read_doc() -> toml_edit::DocumentMut {
    file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .filter(|t| t.len() <= 64 * 1024)
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .unwrap_or_default()
}

/// The choices saved now.
fn choices() -> Choices {
    let doc = read_doc();
    let mut c = Choices::default();
    if let Some(p) = doc
        .get("pressure")
        .and_then(toml_edit::Item::as_str)
        .filter(|p| PRESSURES.contains(p))
    {
        c.pressure = p.to_owned();
    }
    if let Some(b) = doc
        .get("side_button")
        .and_then(toml_edit::Item::as_str)
        .filter(|b| SIDE_BUTTONS.contains(b))
    {
        c.side_button = b.to_owned();
    }
    if let Some(on) = doc.get("ignore_hand").and_then(toml_edit::Item::as_bool) {
        c.ignore_hand = on;
    }
    c
}

/// Change `pen.toml` with `f`, keeping what it does not touch, and tell the compositor.
fn change(f: impl FnOnce(&mut toml_edit::DocumentMut)) -> bool {
    let Some(path) = file() else { return false };
    let mut doc = read_doc();
    f(&mut doc);
    let Some(dir) = path.parent() else {
        return false;
    };
    let tmp = path.with_extension("toml.new");
    let ok = std::fs::create_dir_all(dir).is_ok()
        && std::fs::write(&tmp, doc.to_string()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok();
    if ok {
        let _ = crate::control::send(&json!({"cmd": "reload-pen"}));
    }
    ok
}

/// The `[calibration]` table, made if missing.
fn calibration_table(doc: &mut toml_edit::DocumentMut) -> Option<&mut toml_edit::Table> {
    if !doc
        .get("calibration")
        .is_some_and(toml_edit::Item::is_table)
    {
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        doc.insert("calibration", toml_edit::Item::Table(t));
    }
    doc.get_mut("calibration")?.as_table_mut()
}

/// What the pen did last, for the values under the test area.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Values {
    /// 0 to 1.
    pressure: f64,
    /// Degrees from upright.
    tilt: f64,
    eraser: bool,
    /// A pen button is held.
    pressed: bool,
    /// What the pen can report; before the pen is first seen, everything shows.
    seen: bool,
    has_pressure: bool,
    has_tilt: bool,
}

/// The test area: its strokes and live values, kept while Settings draws the page again.
#[derive(Default)]
pub(super) struct PenTest {
    /// Each stroke: points as parts of the area's width and height, with pressure.
    strokes: RefCell<Vec<Vec<(f64, f64, f64)>>>,
    /// A stroke is being drawn.
    drawing: Cell<bool>,
    values: Cell<Values>,
    /// The labels showing the values, and the area, on the page shown now.
    shown: RefCell<Option<Shown>>,
    /// The values are due to be shown again.
    due: Cell<bool>,
}

impl std::fmt::Debug for PenTest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PenTest") // text-check: not for people (debug output)
            .field("strokes", &self.strokes.borrow().len())
            .finish_non_exhaustive()
    }
}

struct Shown {
    area: glib::WeakRef<gtk4::DrawingArea>,
    pressure: (glib::WeakRef<gtk4::Box>, glib::WeakRef<gtk4::Label>),
    tilt: (glib::WeakRef<gtk4::Box>, glib::WeakRef<gtk4::Label>),
    tool: glib::WeakRef<gtk4::Label>,
    button: glib::WeakRef<gtk4::Label>,
}

impl PenTest {
    /// Show the values now, as words.
    fn show(&self, text: &Text) {
        self.due.set(false);
        let v = self.values.get();
        let shown = self.shown.borrow();
        let Some(s) = shown.as_ref() else { return };
        let set = |l: &glib::WeakRef<gtk4::Label>, words: String| {
            if let Some(l) = l.upgrade() {
                l.set_text(&words);
            }
        };
        let percent = (v.pressure * 100.0).round().clamp(0.0, 100.0) as u32;
        let degrees = v.tilt.round().clamp(0.0, 90.0) as u32;
        set(&s.pressure.1, tr!(text, "shell-percent", value = percent));
        set(&s.tilt.1, tr!(text, "shell-pen-degrees", value = degrees));
        set(
            &s.tool,
            if v.eraser {
                tr!(text, "shell-pen-tool-eraser")
            } else {
                tr!(text, "shell-pen-tool-pen")
            },
        );
        set(
            &s.button,
            if v.pressed {
                tr!(text, "shell-pen-button-pressed")
            } else {
                tr!(text, "shell-pen-button-none")
            },
        );
        // Values the pen cannot report are left out (docs/06).
        for (cell, has) in [(&s.pressure.0, v.has_pressure), (&s.tilt.0, v.has_tilt)] {
            if let Some(c) = cell.upgrade() {
                c.set_visible(!v.seen || has);
            }
        }
    }

    /// The pen did something: keep its values and show them within [`VALUES_EVERY`].
    fn note(self: &Rc<Self>, text: &Rc<Text>, g: &gtk4::GestureStylus) {
        let mut v = self.values.get();
        if let Some(tool) = g.device_tool() {
            v.seen = true;
            v.eraser = tool.tool_type() == gdk::DeviceToolType::Eraser;
            let axes = tool.axes();
            v.has_pressure = axes.contains(gdk::AxisFlags::PRESSURE);
            v.has_tilt =
                axes.contains(gdk::AxisFlags::XTILT) || axes.contains(gdk::AxisFlags::YTILT);
        }
        if let Some(p) = g.axis(gdk::AxisUse::Pressure).filter(|p| p.is_finite()) {
            v.pressure = p.clamp(0.0, 1.0);
        }
        let tx = g.axis(gdk::AxisUse::Xtilt).filter(|t| t.is_finite());
        let ty = g.axis(gdk::AxisUse::Ytilt).filter(|t| t.is_finite());
        if tx.is_some() || ty.is_some() {
            // GTK gives each tilt as -1 to 1, for -90 to 90 degrees.
            v.tilt = tx.unwrap_or(0.0).hypot(ty.unwrap_or(0.0)) * 90.0;
        }
        let state = g.current_event_state();
        v.pressed =
            state.intersects(gdk::ModifierType::BUTTON2_MASK | gdk::ModifierType::BUTTON3_MASK);
        self.values.set(v);
        if !self.due.replace(true) {
            let me = Rc::clone(self);
            let text = Rc::clone(text);
            glib::timeout_add_local_once(VALUES_EVERY, move || me.show(&text));
        }
    }

    fn redraw_area(&self) {
        if let Some(a) = self.shown.borrow().as_ref().and_then(|s| s.area.upgrade()) {
            a.queue_draw();
        }
    }

    /// The eraser takes away the strokes it touches.
    fn erase_at(&self, x: f64, y: f64, reach: f64) {
        self.strokes
            .borrow_mut()
            .retain(|s| !s.iter().any(|(px, py, _)| (px - x).hypot(py - y) <= reach));
    }
}

/// The test area: draws the strokes, takes the pen.
fn test_area(ui: &Ui, text: &Rc<Text>, test: &Rc<PenTest>, width: i32) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::new();
    area.add_css_class("ki-group");
    area.set_overflow(gtk4::Overflow::Hidden);
    area.add_css_class("ki-pen-area");
    // As wide as the page, and as tall as the design's area for its width.
    area.set_content_height((f64::from(width.max(1)) * 0.4) as i32);
    area.set_hexpand(true);
    ui.named(&area, &tr!(text, "shell-pen-draw"));
    let ink = ui.tokens.colors.text;
    let paper = ui.tokens.colors.background;
    {
        let test = Rc::clone(test);
        area.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (f64::from(w), f64::from(h));
            set_color(cr, paper);
            let _ = cr.paint();
            set_color(cr, ink);
            cr.set_line_cap(gtk4::cairo::LineCap::Round);
            cr.set_line_join(gtk4::cairo::LineJoin::Round);
            // The design's widths: 1.5 to 14.5 units on an area 1100 units wide.
            let unit = w / 1100.0;
            for stroke in test.strokes.borrow().iter() {
                for pair in stroke.windows(2) {
                    let [(x0, y0, _), (x1, y1, p)] = pair else {
                        continue;
                    };
                    cr.set_line_width((1.5 + 13.0 * p) * unit);
                    cr.move_to(x0 * w, y0 * h);
                    cr.line_to(x1 * w, y1 * h);
                    let _ = cr.stroke();
                }
                if let [(x, y, p)] = stroke.as_slice() {
                    cr.arc(
                        x * w,
                        y * h,
                        (1.5 + 13.0 * p) * unit / 2.0,
                        0.0,
                        std::f64::consts::TAU,
                    );
                    let _ = cr.fill();
                }
            }
        });
    }
    let stylus = gtk4::GestureStylus::new();
    let point = |g: &gtk4::GestureStylus, x: f64, y: f64| {
        let (w, h) = g.widget().map_or((1.0, 1.0), |a| {
            (f64::from(a.width().max(1)), f64::from(a.height().max(1)))
        });
        let p = g
            .axis(gdk::AxisUse::Pressure)
            .filter(|p| p.is_finite())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        ((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0), p)
    };
    {
        let (test, text) = (Rc::clone(test), Rc::clone(text));
        stylus.connect_down(move |g, x, y| {
            test.note(&text, g);
            let (px, py, p) = point(g, x, y);
            if test.values.get().eraser {
                test.erase_at(px, py, 0.03);
            } else {
                let mut strokes = test.strokes.borrow_mut();
                if strokes.len() >= MAX_STROKES {
                    strokes.remove(0);
                }
                strokes.push(vec![(px, py, p)]);
                test.drawing.set(true);
            }
            test.redraw_area();
        });
    }
    {
        let (test, text) = (Rc::clone(test), Rc::clone(text));
        stylus.connect_motion(move |g, x, y| {
            test.note(&text, g);
            let (px, py, p) = point(g, x, y);
            if test.values.get().eraser {
                if g.axis(gdk::AxisUse::Pressure).is_some_and(|p| p > 0.0) || test.drawing.get() {
                    test.erase_at(px, py, 0.03);
                    test.redraw_area();
                }
                return;
            }
            if !test.drawing.get() {
                return;
            }
            if let Some(s) = test.strokes.borrow_mut().last_mut()
                && s.len() < MAX_POINTS
            {
                s.push((px, py, p));
            }
            test.redraw_area();
        });
    }
    {
        let (test, text) = (Rc::clone(test), Rc::clone(text));
        stylus.connect_up(move |g, _, _| {
            test.drawing.set(false);
            let mut v = test.values.get();
            v.pressure = 0.0;
            test.values.set(v);
            test.note(&text, g);
        });
    }
    {
        let (test, text) = (Rc::clone(test), Rc::clone(text));
        stylus.connect_proximity(move |g, _, _| test.note(&text, g));
    }
    area.add_controller(stylus);
    area
}

fn set_color(cr: &gtk4::cairo::Context, c: crate::theme::Rgb) {
    let [r, g, b] = c.0;
    cr.set_source_rgb(
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    );
}

/// One of the four values: its name over the value.
fn value_cell(ui: &Ui, name: &str) -> (gtk4::Box, gtk4::Label) {
    let cell = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 / 2);
    cell.add_css_class("ki-stat");
    cell.set_hexpand(true);
    let n = ui.text_label(name);
    n.set_xalign(0.5);
    let v = ui.text_label("");
    v.add_css_class("ki-stat-number");
    v.set_xalign(0.5);
    v.set_accessible_role(gtk4::AccessibleRole::Status);
    v.update_property(&[gtk4::accessible::Property::Label(name)]);
    cell.append(&n);
    cell.append(&v);
    (cell, v)
}

impl SettingsTab {
    /// The compositor's report on pens.
    pub fn set_pen(&self, p: &PenState) {
        let was = self.pen.replace(p.clone());
        if let Some(c) = self.pen_calibration.borrow().as_ref() {
            c.pen_state(p);
        }
        if was != *p && matches!(self.stack.borrow().last(), None | Some(Screen::Pen)) {
            self.redraw();
        }
    }

    /// The Pen row in Settings, when there is a pen.
    pub(super) fn pen_row(self: &Rc<Self>, ui: &Ui) -> Option<gtk4::Button> {
        if !self.pen.borrow().any() {
            return None;
        }
        let b = ui.row(
            &tr!(self.text, "shell-pen-title"),
            &tr!(self.text, "shell-pen-row-value"),
            true,
        );
        self.opens(&b, Screen::Pen);
        Some(b)
    }

    /// Pen: the test area, its values, and the pen's choices (design `Pen`).
    pub(super) fn pen_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-pen-title")));
        let width = self.width.get().max(1);

        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let h = ui.heading(&tr!(t, "shell-pen-draw"));
        h.set_hexpand(true);
        h.set_xalign(0.0);
        head.append(&h);
        let clear = ui.button(&tr!(t, "shell-pen-clear"), false);
        {
            let test = Rc::clone(&self.pen_test);
            clear.connect_clicked(move |_| {
                test.strokes.borrow_mut().clear();
                test.redraw_area();
            });
        }
        head.append(&clear);
        page.append(&head);

        let area = test_area(ui, t, &self.pen_test, width);
        page.append(&area);

        let values = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        values.add_css_class("ki-group");
        values.set_overflow(gtk4::Overflow::Hidden);
        values.add_css_class("ki-stats-numbers");
        values.set_homogeneous(true);
        let (pc, pv) = value_cell(ui, &tr!(t, "shell-pen-pressure"));
        let (tc, tv) = value_cell(ui, &tr!(t, "shell-pen-tilt"));
        let (oc, ov) = value_cell(ui, &tr!(t, "shell-pen-tool"));
        let (bc, bv) = value_cell(ui, &tr!(t, "shell-pen-button"));
        for c in [&pc, &tc, &oc, &bc] {
            values.append(c);
        }
        page.append(&values);
        self.pen_test.shown.replace(Some(Shown {
            area: area.downgrade(),
            pressure: (pc.downgrade(), pv.downgrade()),
            tilt: (tc.downgrade(), tv.downgrade()),
            tool: ov.downgrade(),
            button: bv.downgrade(),
        }));
        self.pen_test.show(t);

        let c = choices();
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        // Calibration only for a pen built into the screen (docs/06).
        if let Some(d) = self.pen.borrow().built_in().cloned() {
            let value = if d.calibrated {
                tr!(t, "shell-pen-done")
            } else {
                tr!(t, "shell-pen-not-done")
            };
            let b = ui.row(&tr!(t, "shell-pen-calibrate"), &value, true);
            let me = Rc::clone(self);
            let u = ui.clone();
            b.connect_clicked(move |_| me.open_calibration(&u));
            rows.push(b.upcast());
            if d.calibrated {
                let reset = ui.row(&tr!(t, "shell-pen-reset"), "", false);
                let me = Rc::clone(self);
                let key = d.key.clone();
                reset.connect_clicked(move |_| {
                    let saved = change(|doc| {
                        if let Some(cal) = calibration_table(doc) {
                            cal.remove(&key);
                        }
                    });
                    if !saved {
                        me.note.replace(Some(tr!(me.text, "shell-pen-not-saved")));
                    }
                    me.redraw();
                });
                rows.push(reset.upcast());
            }
        }

        // Pressure: Soft, Normal or Firm, side by side in the row.
        let pressure_row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        pressure_row.add_css_class("ki-row");
        let n = ui.text_label(&tr!(t, "shell-pen-pressure"));
        n.set_hexpand(true);
        n.set_xalign(0.0);
        pressure_row.append(&n);
        let names = [
            tr!(t, "shell-pen-soft"),
            tr!(t, "shell-pen-normal"),
            tr!(t, "shell-pen-firm"),
        ];
        let at = PRESSURES.iter().position(|p| *p == c.pressure).unwrap_or(1);
        let me = Rc::clone(self);
        let pick: Rc<dyn Fn(usize)> = Rc::new(move |i| {
            let Some(p) = PRESSURES.get(i) else { return };
            if !change(|doc| {
                doc.insert("pressure", toml_edit::value(*p));
            }) {
                me.note.replace(Some(tr!(me.text, "shell-pen-not-saved")));
            }
            me.redraw();
        });
        let room = width
            - ui.text_width(&tr!(t, "shell-pen-pressure"), ui.tokens.text_body, false)
            - ui.tokens.gap as i32 * 4;
        let seg = self.pick_one(ui, &names, at, room, pick);
        if seg.has_css_class("ki-group") {
            // The choices did not fit beside the name: they go under it.
            pressure_row.set_orientation(gtk4::Orientation::Vertical);
            n.set_hexpand(false);
        }
        pressure_row.append(&seg);
        rows.push(pressure_row.upcast());

        let hand = ui.switch_row(&tr!(t, "shell-pen-ignore-hand"), c.ignore_hand);
        if let Some(sw) = hand.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            sw.connect_toggled(move |s| {
                let on = s.is_active();
                if !change(|doc| {
                    doc.insert("ignore_hand", toml_edit::value(on));
                }) {
                    me.note.replace(Some(tr!(me.text, "shell-pen-not-saved")));
                    me.redraw();
                }
            });
        }
        rows.push(hand.upcast());

        let side = ui.row(
            &tr!(t, "shell-pen-side-button"),
            &self.side_button_words(&c.side_button),
            true,
        );
        self.opens(&side, Screen::PenSideButton);
        rows.push(side.upcast());
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
    }

    fn side_button_words(&self, key: &str) -> String {
        match key {
            "right-click" => tr!(self.text, "shell-pen-side-right-click"),
            "nothing" => tr!(self.text, "shell-pen-side-nothing"),
            _ => tr!(self.text, "shell-pen-side-erase"),
        }
    }

    /// Side Button: Erase, Right Click or Nothing.
    pub(super) fn pen_side_button_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-pen-side-button")));
        let now = choices().side_button;
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for key in SIDE_BUTTONS {
            let chosen = key == now;
            let b = ui.choice(
                &Choice {
                    name: self.side_button_words(key),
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
                    if !change(|doc| {
                        doc.insert("side_button", toml_edit::value(key));
                    }) {
                        me.note.replace(Some(tr!(me.text, "shell-pen-not-saved")));
                    }
                    me.redraw();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    /// Open the full-screen calibration (design `PenCalibrate`).
    fn open_calibration(self: &Rc<Self>, ui: &Ui) {
        if self.pen_calibration.borrow().is_some() {
            return;
        }
        let me = Rc::downgrade(self);
        let closed: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(me) = me.upgrade() {
                me.pen_calibration.replace(None);
                me.redraw();
            }
        });
        let cal = Calibration::open(Rc::clone(&self.text), ui.clone(), closed);
        self.pen_calibration.replace(Some(cal));
    }
}

/// Where calibration is.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// Waiting for a tap on cross `n` (from 0).
    Cross(usize),
    /// Cross `n` again: its tap was far from the others.
    Again(usize),
    /// The new position is being tried, for 15 seconds, until Save is tapped with the pen.
    Trying {
        device: String,
        matrix: Vec<f64>,
        before: f64,
        after: f64,
    },
    /// Save was not tapped with the pen in time.
    NotKept,
    /// The pen cannot be calibrated now.
    Cannot,
}

/// The full-screen calibration page: five crosses, then the result (docs/06).
pub(super) struct Calibration {
    text: Rc<Text>,
    ui: Ui,
    window: gtk4::Window,
    fixed: gtk4::Fixed,
    cross: gtk4::Image,
    words: gtk4::Box,
    buttons: gtk4::Box,
    /// Save, while it is shown: the pen's taps on it keep the new position.
    save_button: RefCell<glib::WeakRef<gtk4::Button>>,
    size: Cell<(f64, f64)>,
    step: RefCell<Step>,
    /// For each cross: where it is and where the pen tapped, in the window's points.
    points: RefCell<[Option<[f64; 4]>; 5]>,
    note: RefCell<Option<String>>,
    closed: Rc<dyn Fn()>,
}

impl std::fmt::Debug for Calibration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Calibration") // text-check: not for people (debug output)
            .field("step", &self.step.borrow())
            .finish_non_exhaustive()
    }
}

impl Calibration {
    fn open(text: Rc<Text>, ui: Ui, closed: Rc<dyn Fn()>) -> Rc<Calibration> {
        let window = gtk4::Window::builder()
            .title(tr!(text, "shell-pen-calibrate-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-pen-calibrate"));
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        let overlay = gtk4::Overlay::new();
        overlay.add_css_class("ki-page");
        let back = gtk4::DrawingArea::new();
        back.set_hexpand(true);
        back.set_vexpand(true);
        ui.decorative(&back);
        overlay.set_child(Some(&back));
        let fixed = gtk4::Fixed::new();
        fixed.set_can_target(false);
        let cross = ui.icon("plus-circle", 10.0);
        fixed.put(&cross, 0.0, 0.0);
        overlay.add_overlay(&fixed);
        let column = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 4);
        column.set_vexpand(true);
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        let buttons = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        buttons.set_halign(gtk4::Align::Center);
        // The words in the middle and the buttons low down, as in the design.
        words.set_vexpand(true);
        words.set_valign(gtk4::Align::Center);
        column.append(&words);
        column.append(&buttons);
        let margin = ui.px(8.0);
        column.set_margin_start(margin);
        column.set_margin_end(margin);
        column.set_margin_bottom(ui.px(25.0));
        overlay.add_overlay(&column);
        window.set_child(Some(&overlay));

        let cal = Rc::new(Calibration {
            text,
            ui,
            window,
            fixed,
            cross,
            words,
            buttons,
            save_button: RefCell::new(glib::WeakRef::new()),
            size: Cell::new((1.0, 1.0)),
            step: RefCell::new(Step::Cross(0)),
            points: RefCell::new([None; 5]),
            note: RefCell::new(None),
            closed,
        });
        {
            let weak = Rc::downgrade(&cal);
            back.connect_resize(move |_, w, h| {
                if let Some(c) = weak.upgrade() {
                    c.size.set((f64::from(w.max(1)), f64::from(h.max(1))));
                    c.place_cross();
                }
            });
        }
        // Taps count only from the pen; a finger can still press Cancel.
        let stylus = gtk4::GestureStylus::new();
        {
            let weak = Rc::downgrade(&cal);
            let root = overlay.clone();
            stylus.connect_down(move |_, x, y| {
                let Some(c) = weak.upgrade() else { return };
                let button = root.pick(x, y, gtk4::PickFlags::DEFAULT).and_then(|w| {
                    w.clone()
                        .downcast::<gtk4::Button>()
                        .ok()
                        .or_else(|| w.ancestor(gtk4::Button::static_type()).and_downcast())
                });
                match button {
                    // The pen on Save: the new position works (docs/06).
                    Some(b) if c.save_button.borrow().upgrade().as_ref() == Some(&b) => c.save(),
                    Some(_) => {}
                    None => c.tapped(x, y),
                }
            });
        }
        overlay.add_controller(stylus);
        cal.start();
        cal.window.present();
        cal
    }

    /// Collect taps from the first cross.
    fn start(self: &Rc<Self>) {
        self.points.replace([None; 5]);
        self.note.replace(None);
        let ok = crate::control::send(&json!({"cmd": "pen-calibrate", "value": "start"})).is_ok();
        self.step
            .replace(if ok { Step::Cross(0) } else { Step::Cannot });
        self.draw();
    }

    /// Where cross `n` is, in the window's points.
    fn cross_at(&self, n: usize) -> (f64, f64) {
        let (w, h) = self.size.get();
        let (fx, fy) = CROSSES.get(n).copied().unwrap_or((0.5, 0.5));
        (fx * w, fy * h)
    }

    fn place_cross(&self) {
        let n = match *self.step.borrow() {
            Step::Cross(n) | Step::Again(n) => Some(n),
            _ => None,
        };
        self.cross.set_visible(n.is_some());
        if let Some(n) = n {
            let (x, y) = self.cross_at(n);
            let half = f64::from(self.cross.pixel_size()) / 2.0;
            self.fixed.move_(&self.cross, x - half, y - half);
        }
    }

    fn tapped(self: &Rc<Self>, x: f64, y: f64) {
        let n = match *self.step.borrow() {
            Step::Cross(n) | Step::Again(n) => n,
            _ => return,
        };
        let (cx, cy) = self.cross_at(n);
        if let Some(slot) = self.points.borrow_mut().get_mut(n) {
            *slot = Some([cx, cy, x, y]);
        }
        let missing = self.points.borrow().iter().position(Option::is_none);
        match missing {
            Some(next) => {
                self.step.replace(Step::Cross(next));
                self.draw();
            }
            None => self.fit(),
        }
    }

    /// All five taps: the compositor fits them and tries the result.
    fn fit(self: &Rc<Self>) {
        let points: Vec<Value> = self
            .points
            .borrow()
            .iter()
            .flatten()
            .map(|p| json!(p))
            .collect();
        let reply =
            crate::control::ask(&json!({"cmd": "pen-calibrate", "value": "fit", "points": points}));
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let step = match reply {
            Ok(v) => match v.get("redo").and_then(Value::as_u64) {
                Some(i) => {
                    let i = usize::try_from(i).unwrap_or(0).min(4);
                    if let Some(slot) = self.points.borrow_mut().get_mut(i) {
                        *slot = None;
                    }
                    Step::Again(i)
                }
                None => match (
                    v.get("device").and_then(Value::as_str),
                    v.get("matrix").and_then(Value::as_array),
                ) {
                    (Some(device), Some(m)) if m.len() == 6 => Step::Trying {
                        device: device.to_owned(),
                        matrix: m.iter().filter_map(Value::as_f64).collect(),
                        before: num(&v, "before_mm"),
                        after: num(&v, "after_mm"),
                    },
                    _ => Step::Cannot,
                },
            },
            Err(_) => Step::Cannot,
        };
        self.step.replace(step);
        self.draw();
    }

    /// The compositor's report: a calibration not saved in time has undone itself.
    fn pen_state(self: &Rc<Self>, p: &PenState) {
        let trying = matches!(*self.step.borrow(), Step::Trying { .. });
        if trying && p.trying.is_none() {
            self.step.replace(Step::NotKept);
            self.draw();
        }
    }

    /// Save, with the pen: the new position works.
    fn save(self: &Rc<Self>) {
        let Step::Trying { device, matrix, .. } = self.step.borrow().clone() else {
            return;
        };
        let saved = change(|doc| {
            if let Some(cal) = calibration_table(doc) {
                let mut arr = toml_edit::Array::new();
                for v in &matrix {
                    arr.push(*v);
                }
                let mut t = toml_edit::Table::new();
                t.insert("matrix", toml_edit::value(arr));
                cal.insert(&device, toml_edit::Item::Table(t));
            }
        });
        if saved {
            self.close(false);
        } else {
            self.note
                .replace(Some(tr!(self.text, "shell-pen-not-saved")));
            self.draw();
        }
    }

    /// Leave; `cancel` drops a calibration not saved.
    fn close(&self, cancel: bool) {
        if cancel {
            let _ = crate::control::send(&json!({"cmd": "pen-calibrate", "value": "cancel"}));
        }
        self.window.close();
        (self.closed)();
    }

    fn draw(self: &Rc<Self>) {
        let t = &self.text;
        let ui = &self.ui;
        while let Some(c) = self.words.first_child() {
            self.words.remove(&c);
        }
        while let Some(c) = self.buttons.first_child() {
            self.buttons.remove(&c);
        }
        let step = self.step.borrow().clone();
        let (title, text) = match &step {
            Step::Cross(n) => (
                tr!(t, "shell-pen-cross-title"),
                tr!(t, "shell-pen-cross-text", n = n + 1),
            ),
            Step::Again(n) => (
                tr!(t, "shell-pen-cross-title"),
                tr!(t, "shell-pen-cross-again", n = n + 1),
            ),
            Step::Trying { before, after, .. } => (
                tr!(t, "shell-pen-measured"),
                tr!(
                    t,
                    "shell-pen-measured-text",
                    before = format!("{before:.1}"),
                    after = format!("{after:.1}")
                ),
            ),
            Step::NotKept => (
                tr!(t, "shell-pen-not-kept-title"),
                tr!(t, "shell-pen-not-kept"),
            ),
            Step::Cannot => (tr!(t, "shell-pen-cannot-title"), tr!(t, "shell-pen-cannot")),
        };
        let h = ui.heading(&title);
        h.add_css_class("ki-message-title");
        h.set_wrap(true);
        h.set_justify(gtk4::Justification::Center);
        h.set_xalign(0.5);
        self.words.append(&h);
        let p = ui.paragraph(&text);
        p.set_justify(gtk4::Justification::Center);
        p.set_xalign(0.5);
        self.words.append(&p);
        if let Some(n) = self.note.borrow().as_ref() {
            let l = ui.paragraph(n);
            l.set_justify(gtk4::Justification::Center);
            l.set_xalign(0.5);
            self.words.append(&l);
        }
        // With the cross in the middle, the words go above it.
        let center = matches!(step, Step::Cross(4) | Step::Again(4));
        self.words.set_valign(if center {
            gtk4::Align::Start
        } else {
            gtk4::Align::Center
        });
        self.words
            .set_margin_top(if center { self.ui.px(25.0) } else { 0 });

        let wide = self.ui.px(50.0);
        let add = |b: &gtk4::Button| {
            b.set_size_request(wide, -1);
            self.buttons.append(b);
        };
        if let Step::Trying { .. } = step {
            let save = ui.button(&tr!(t, "shell-pen-save"), true);
            // Save counts only from the pen, which shows the new position works (docs/06): the
            // pen's tap is taken by the page, so a click here is a finger's.
            let weak = Rc::downgrade(self);
            save.connect_clicked(move |_| {
                if let Some(c) = weak.upgrade()
                    && matches!(*c.step.borrow(), Step::Trying { .. })
                {
                    c.note.replace(Some(tr!(c.text, "shell-pen-save-with-pen")));
                    c.draw();
                }
            });
            self.save_button.replace(save.downgrade());
            add(&save);
        }
        if matches!(step, Step::Trying { .. } | Step::NotKept) {
            let again = ui.button(&tr!(t, "shell-pen-try-again"), false);
            let weak = Rc::downgrade(self);
            again.connect_clicked(move |_| {
                if let Some(c) = weak.upgrade() {
                    c.start();
                }
            });
            add(&again);
        }
        let cancel = ui.button(&tr!(t, "shell-pen-cancel"), false);
        let weak = Rc::downgrade(self);
        cancel.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.close(true);
            }
        });
        add(&cancel);
        self.place_cross();
    }
}
