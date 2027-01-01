// SPDX-License-Identifier: MIT OR Apache-2.0
//! The shared components and page templates (docs/10). Pages are made only from these; GTK's own
//! widgets are never placed on a page directly.
//!
//! Every control gets a name in the person's language when it is made, through [`Ui::named`], and
//! [`Ui::unnamed`] finds any that did not (docs/10: "An automatic test opens every page and fails
//! if any control has no name").

mod parts;
mod templates;

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use koreink_text::{Direction, Text};

use crate::theme::Tokens;

pub use parts::{Choice, ICON_MM, Tab, Tile, entry_of, typing_in};
pub use templates::{Footer, Group};

/// Where the icons are in the program's resources.
const ICON_PATH: &str = "/org/koreink/shell/icons";

/// Icons packed by `build.rs`.
static ICONS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icons.gresource"));

/// Make the bundled icons available to GTK. Call once, after GTK has started.
pub fn register_icons(display: &gdk::Display) -> Result<(), glib::Error> {
    let resource = gio::Resource::from_data(&glib::Bytes::from_static(ICONS))?;
    gio::resources_register(&resource);
    gtk4::IconTheme::for_display(display).add_resource_path(ICON_PATH);
    Ok(())
}

/// Apply `tokens` as the stylesheet for `display`, replacing the one applied before.
pub fn apply_theme(
    display: &gdk::Display,
    tokens: &Tokens,
    old: Option<&gtk4::CssProvider>,
) -> gtk4::CssProvider {
    if let Some(old) = old {
        gtk4::style_context_remove_provider_for_display(display, old);
    }
    let css = gtk4::CssProvider::new();
    css.load_from_string(&crate::theme::css(tokens));
    gtk4::style_context_add_provider_for_display(
        display,
        &css,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    css
}

/// A control and the name it was given, kept for the label check.
type Named = (glib::WeakRef<gtk4::Widget>, String);

/// What to do on a long press, kept so `--press` can do it too.
#[derive(Clone)]
struct Hold(glib::WeakRef<gtk4::Widget>, String, Rc<dyn Fn()>);

impl std::fmt::Debug for Hold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Hold").field(&self.1).finish_non_exhaustive()
    }
}

/// A page footer's Previous and Next buttons, so the wheel can press them (D96).
type Pager = (glib::WeakRef<gtk4::Button>, glib::WeakRef<gtk4::Button>);

/// What every component needs: the person's text, the theme tokens, and the list of names given.
#[derive(Debug, Clone)]
pub struct Ui {
    /// Text in the person's language.
    pub text: Rc<Text>,
    /// The theme, worked out for this screen.
    pub tokens: Rc<Tokens>,
    /// Pixels per millimetre, as the tokens were made with.
    pub px_per_mm: f64,
    names: Rc<RefCell<Vec<Named>>>,
    holds: Rc<RefCell<Vec<Hold>>>,
    pagers: Rc<RefCell<Vec<Pager>>>,
}

impl Ui {
    /// A new context.
    pub fn new(text: Rc<Text>, tokens: Rc<Tokens>, px_per_mm: f64) -> Ui {
        Ui {
            text,
            tokens,
            px_per_mm,
            names: Rc::default(),
            holds: Rc::default(),
            pagers: Rc::default(),
        }
    }

    /// The same context with new theme tokens, keeping the names given so far, so `--press`
    /// still finds controls drawn after a change of look.
    pub fn with_tokens(&self, tokens: Rc<Tokens>) -> Ui {
        Ui {
            tokens,
            ..self.clone()
        }
    }

    /// True when the interface language is written right to left.
    pub fn rtl(&self) -> bool {
        self.text.direction() == Direction::Rtl
    }

    /// `mm` in pixels.
    pub fn px(&self, mm: f64) -> i32 {
        let v = (mm * self.px_per_mm).round();
        if v.is_finite() && v > 0.0 && v < f64::from(i32::MAX) {
            // In range, checked above.
            #[expect(clippy::cast_possible_truncation, reason = "checked to fit")]
            let p = v as i32;
            p
        } else {
            0
        }
    }

    /// Give `widget` its name for people: GTK's accessible label, remembered for the check.
    pub fn named<W: IsA<gtk4::Widget>>(&self, widget: &W, name: &str) {
        widget
            .upcast_ref::<gtk4::Widget>()
            .update_property(&[gtk4::accessible::Property::Label(name)]);
        self.names.borrow_mut().push((
            widget.upcast_ref::<gtk4::Widget>().downgrade(),
            name.to_owned(),
        ));
    }

    /// The name given to `widget`, the newest if it was given more than one.
    pub fn name_of(&self, widget: &gtk4::Widget) -> Option<String> {
        self.names
            .borrow()
            .iter()
            .rev()
            .find(|(w, _)| w.upgrade().as_ref() == Some(widget))
            .map(|(_, n)| n.clone())
    }

    /// The named text fields shown under `root`, each name once (the newest field with it).
    pub fn named_fields(&self, root: &impl IsA<gtk4::Widget>) -> Vec<(String, gtk4::Entry)> {
        let mut out: Vec<(String, gtk4::Entry)> = Vec::new();
        for (w, name) in self.names.borrow().iter().rev() {
            let Some(e) = w.upgrade().and_downcast::<gtk4::Entry>() else {
                continue;
            };
            if e.is_ancestor(root) && !out.iter().any(|(n, _)| n == name) {
                out.push((name.clone(), e));
            }
        }
        out
    }

    /// Mark a picture as decoration, so screen readers skip it.
    pub fn decorative<W: IsA<gtk4::Widget>>(&self, widget: &W) {
        widget
            .upcast_ref::<gtk4::Widget>()
            .set_accessible_role(gtk4::AccessibleRole::Presentation);
    }

    /// An icon from the bundled set, `size_mm` tall. Direction icons are mirrored in
    /// right-to-left languages (docs/10).
    pub fn icon(&self, name: &str, size_mm: f64) -> gtk4::Image {
        let name = if self.rtl() { mirror(name) } else { name };
        let image = gtk4::Image::from_icon_name(&format!("ki-{name}-symbolic")); // text-check: not for people
        image.set_pixel_size(self.px(size_mm));
        self.decorative(&image);
        image
    }

    /// Do `action` when `widget`, named `name`, is pressed and held, as for a book's details
    /// (docs/10), or clicked with a mouse's right button (D96). The press then does not count as
    /// a tap.
    pub fn on_hold<W: IsA<gtk4::Widget>>(&self, widget: &W, name: &str, action: Rc<dyn Fn()>) {
        let g = gtk4::GestureLongPress::new();
        g.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let a = action.clone();
        g.connect_pressed(move |g, _, _| {
            g.set_state(gtk4::EventSequenceState::Claimed);
            a();
        });
        widget.add_controller(g);
        let right = gtk4::GestureClick::new();
        right.set_button(gdk::BUTTON_SECONDARY);
        right.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let a = action.clone();
        right.connect_pressed(move |g, _, _, _| {
            g.set_state(gtk4::EventSequenceState::Claimed);
            a();
        });
        widget.add_controller(right);
        self.holds.borrow_mut().push(Hold(
            widget.upcast_ref::<gtk4::Widget>().downgrade(),
            name.to_owned(),
            action,
        ));
    }

    /// Remember a page footer's Previous and Next, so the wheel turns pages (D96).
    pub(crate) fn add_pager(&self, prev: &gtk4::Button, next: &gtk4::Button) {
        let mut pagers = self.pagers.borrow_mut();
        pagers.retain(|(p, n)| p.upgrade().is_some() && n.upgrade().is_some());
        pagers.push((prev.downgrade(), next.downgrade()));
    }

    /// Turn pages with the wheel or two fingers on a touchpad in `window`: one notch, one page,
    /// as Previous and Next do. Nothing in the window ever scrolls smoothly (docs/04, "Visual
    /// rules"); a slider under the pointer keeps the wheel for itself (D96).
    pub fn wheel_pages<W: IsA<gtk4::Widget>>(&self, window: &W) {
        let c = gtk4::EventControllerScroll::new(
            gtk4::EventControllerScrollFlags::BOTH_AXES
                | gtk4::EventControllerScrollFlags::DISCRETE,
        );
        c.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let pagers = self.pagers.clone();
        let rtl = self.rtl();
        c.connect_scroll(move |c, dx, dy| {
            let Some(window) = c.widget() else {
                return glib::Propagation::Stop;
            };
            let over_slider = c
                .current_event()
                .and_then(|e| e.position())
                .and_then(|(x, y)| window.pick(x, y, gtk4::PickFlags::DEFAULT))
                .is_some_and(|w| {
                    std::iter::successors(Some(w), gtk4::prelude::WidgetExt::parent)
                        .any(|w| w.is::<gtk4::Range>())
                });
            if over_slider {
                return glib::Propagation::Proceed;
            }
            // Down, or towards the end of the line, is the next page.
            let ahead = if dy != 0.0 {
                dy > 0.0
            } else if dx != 0.0 {
                (dx > 0.0) != rtl
            } else {
                return glib::Propagation::Stop;
            };
            let pager = pagers.borrow().iter().rev().find_map(|(p, n)| {
                let (p, n) = (p.upgrade()?, n.upgrade()?);
                (n.is_mapped()
                    && n.root()
                        .is_some_and(|r| r.upcast_ref::<gtk4::Widget>() == &window))
                .then_some((p, n))
            });
            if let Some((prev, next)) = pager {
                let b = if ahead { next } else { prev };
                if b.is_sensitive() {
                    b.emit_clicked();
                }
            }
            glib::Propagation::Stop
        });
        window.add_controller(c);
    }

    /// Act on the shown control named `name`, as a tap would, for screenshots of a path through
    /// the pages (`--press`). `hold:NAME` presses and holds it. With `typed`, the field named
    /// `name` gets the text and is sent. The newest control with that name wins. False when none
    /// is shown.
    pub fn press(&self, name: &str, typed: Option<&str>) -> bool {
        // Names made with Fluent hold invisible marks around each value; a typed name has none.
        let plain = |s: &str| s.replace(['\u{2068}', '\u{2069}'], "");
        let name = &plain(name);
        if let Some(held) = name.strip_prefix("hold:") {
            let found = self
                .holds
                .borrow()
                .iter()
                .rev()
                .find(|h| plain(&h.1) == held && h.0.upgrade().is_some_and(|w| w.is_mapped()))
                .map(|h| h.2.clone());
            return match found {
                Some(action) => {
                    action();
                    true
                }
                None => false,
            };
        }
        let found = self
            .names
            .borrow()
            .iter()
            .rev()
            .filter(|(_, n)| plain(n) == *name)
            .filter_map(|(w, _)| w.upgrade())
            .find(|w| w.is_mapped());
        let Some(w) = found else { return false };
        if let Some(text) = typed {
            let Ok(e) = w.downcast::<gtk4::Entry>() else {
                return false;
            };
            e.set_text(text);
            e.emit_activate();
            return true;
        }
        if let Some(c) = w.downcast_ref::<gtk4::CheckButton>() {
            c.set_active(true);
            return true;
        }
        match w.downcast::<gtk4::Button>() {
            Ok(b) => {
                b.emit_clicked();
                true
            }
            Err(_) => false,
        }
    }

    /// Controls under `root` that have no name for people. Empty means the page passes.
    pub fn unnamed(&self, root: &gtk4::Widget) -> Vec<String> {
        let named: Vec<gtk4::Widget> = self
            .names
            .borrow()
            .iter()
            .filter(|(_, n)| !n.trim().is_empty())
            .filter_map(|(w, _)| w.upgrade())
            .collect();
        let mut missing = Vec::new();
        walk(root, &named, &mut missing);
        missing
    }
}

/// Icons that point a direction, swapped in right-to-left languages. Clocks, media and logos are
/// never mirrored.
fn mirror(name: &str) -> &str {
    match name {
        "caret-left" => "caret-right",
        "caret-right" => "caret-left",
        other => other,
    }
}

/// True for widgets a person can act on.
fn is_control(w: &gtk4::Widget) -> bool {
    w.is::<gtk4::Button>()
        || w.is::<gtk4::CheckButton>()
        || w.is::<gtk4::Entry>()
        || w.is::<gtk4::Range>()
        || w.is::<gtk4::Switch>()
        || w.is::<gtk4::DropDown>()
        || w.is_focusable()
}

fn walk(w: &gtk4::Widget, named: &[gtk4::Widget], missing: &mut Vec<String>) {
    if !w.is_visible() {
        return;
    }
    if is_control(w) {
        if !named.contains(w) {
            missing.push(format!(
                "{} {}",
                w.type_().name(),
                w.css_classes().join(".")
            )); // text-check: not for people (check output)
        }
        // Parts inside a named control belong to it.
        return;
    }
    let mut child = w.first_child();
    while let Some(c) = child {
        walk(&c, named, missing);
        child = c.next_sibling();
    }
}
