// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > USB (docs/25 "USB", D113): what the port does when a computer is at the other
//! end. The root helper `koreink-usb` sets the port up; this keeps the choice, watches for a
//! computer, and shows the pages for USB Mass Storage and the drawing tablet.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use koreink_usb::Function;
use serde_json::json;

use crate::ui::Ui;

/// The root helper.
const HELPER: &str = "/usr/libexec/koreink/koreink-usb"; // text-check: not for people (a path)
/// `shell.toml`: the choice.
pub const KEY: &str = "usb"; // text-check: not for people (a settings key)
/// `shell.toml`: the computer's screen shape for the drawing tablet, in thousandths.
pub const RATIO_KEY: &str = "usb_tablet_ratio"; // text-check: not for people (a settings key)
/// The screen shapes offered, width:height.
pub const RATIOS: [(u32, u32); 4] = [(16, 9), (16, 10), (3, 2), (4, 3)];
/// How often the port is looked at while something is on.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// For pictures in debug builds: pretend there is a port with these, and a computer when the
/// variable says `configured`.
fn fake() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("KOREINK_FAKE_USB").ok() // text-check: not for people (a variable)
    } else {
        None
    }
}

/// The device has a port that can talk to a computer. PCs and computers running Kore Ink have
/// none, and show no USB section.
pub fn shown() -> bool {
    fake().is_some() || koreink_usb::controller().is_some()
}

/// What the port can do, in the order Settings lists it.
pub fn choices(pen: bool) -> Vec<Function> {
    let can = if fake().is_some() {
        vec!["mtp".into(), "mass-storage".into(), "network".into()]
    } else {
        koreink_usb::port().can
    };
    let mut out = Vec::new();
    for (name, f) in [
        ("mtp", Function::Mtp),
        ("mass-storage", Function::MassStorage),
        ("network", Function::Network),
    ] {
        if can.iter().any(|c| c == name) {
            out.push(f);
        }
    }
    if pen {
        out.push(Function::Tablet);
    }
    out.extend(
        koreink_usb::others()
            .into_iter()
            .map(|o| Function::Other(o.id)),
    );
    out.push(Function::Charge);
    out
}

/// The standard choices this port cannot make now, with why, shown greyed below the others so
/// every mode is in view (Erez, 2.0.1).
pub fn unavailable(text: &Text) -> Vec<(Function, String)> {
    if fake().is_some() || !shown() {
        return Vec::new();
    }
    let can = koreink_usb::port().can;
    let has = |n: &str| can.iter().any(|c| c == n);
    let mut out = Vec::new();
    if !has("mtp") {
        out.push((Function::Mtp, tr!(text, "shell-usb-needs-umtprd")));
    }
    if !has("mass-storage") {
        out.push((Function::MassStorage, tr!(text, "shell-usb-needs-books")));
    }
    if !has("network") {
        out.push((Function::Network, tr!(text, "shell-usb-cannot-here")));
    }
    out
}

/// The choice kept in `shell.toml`; MTP where the port has it, else Charge Only.
pub fn chosen() -> Function {
    let saved = crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, KEY))
        .and_then(|t| Function::parse(&t));
    saved.unwrap_or_else(|| {
        if choices(false).contains(&Function::Mtp) {
            Function::Mtp
        } else {
            Function::Charge
        }
    })
}

/// What the port does now: read from the kernel's gadget, or in debug pictures the saved choice.
pub fn in_effect() -> Function {
    if fake().is_some() {
        chosen()
    } else {
        koreink_usb::in_effect()
    }
}

/// A choice's name.
pub fn name(text: &Text, f: &Function) -> String {
    match f {
        Function::Mtp => tr!(text, "shell-usb-mtp"),
        Function::MassStorage => tr!(text, "shell-usb-mass-storage"),
        Function::Network => tr!(text, "shell-usb-network"),
        Function::Tablet => tr!(text, "shell-usb-tablet"),
        Function::Charge => tr!(text, "shell-usb-charge"),
        Function::Other(id) => other_name(text, id),
    }
}

/// An Other choice's name in the person's language, else English.
fn other_name(text: &Text, id: &str) -> String {
    let lang = text.language().language.as_str().to_owned();
    koreink_usb::others()
        .into_iter()
        .find(|o| o.id == id)
        .and_then(|o| {
            let pick = |tag: &str| {
                o.names
                    .iter()
                    .find(|(k, _)| k == tag)
                    .map(|(_, v)| v.clone())
            };
            pick(&lang).or_else(|| pick("en")) // text-check: not for people (a language tag)
        })
        .unwrap_or_else(|| id.to_owned())
}

/// The line under a choice's name.
pub fn note(text: &Text, f: &Function) -> String {
    match f {
        Function::Mtp => tr!(text, "shell-usb-mtp-note"),
        Function::MassStorage => tr!(text, "shell-usb-mass-storage-note"),
        Function::Network => tr!(text, "shell-usb-network-note"),
        Function::Tablet => tr!(text, "shell-usb-tablet-note"),
        Function::Charge => tr!(text, "shell-usb-charge-note"),
        Function::Other(_) => tr!(text, "shell-usb-other-note"),
    }
}

/// The drawing tablet's screen shape now, in thousandths.
fn ratio_milli() -> u32 {
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, RATIO_KEY))
        .and_then(|t| t.parse::<u32>().ok())
        .filter(|r| (100..=10_000).contains(r))
        .unwrap_or(1778)
}

fn milli((w, h): (u32, u32)) -> u32 {
    (w * 1000 + h / 2) / h
}

type Callback = Rc<dyn Fn()>;

thread_local! {
    static USB: RefCell<Option<Rc<Usb>>> = const { RefCell::new(None) };
}

/// The one [`Usb`], once the shell made it.
pub fn get() -> Option<Rc<Usb>> {
    USB.with_borrow(Clone::clone)
}

/// The port: what is on, whether a computer is there, and the two pages.
pub struct Usb {
    text: Rc<Text>,
    ui: RefCell<Ui>,
    window: gtk4::ApplicationWindow,
    /// What the helper set up last.
    on: RefCell<Option<Function>>,
    /// The HID device the drawing tablet writes to.
    tablet: RefCell<Option<String>>,
    /// A computer has set the port up.
    computer: Cell<bool>,
    /// The books partition is with the computer.
    sharing: Cell<bool>,
    /// The page was closed with Done while the computer is still there.
    dismissed: Cell<bool>,
    /// Reading mode's lock, once the compositor said.
    locked: Cell<Option<bool>>,
    /// What went wrong last, for Settings.
    trouble: RefCell<Option<String>>,
    changed: RefCell<Option<Callback>>,
    books_back: RefCell<Option<Callback>>,
}

impl std::fmt::Debug for Usb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Usb")
            .field("on", &self.on.borrow())
            .field("computer", &self.computer.get())
            .finish_non_exhaustive()
    }
}

impl Usb {
    /// The port, doing nothing yet.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<Usb> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-usb-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-usb"));
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        let usb = Rc::new(Usb {
            text,
            ui: RefCell::new(ui),
            window,
            on: RefCell::new(None),
            tablet: RefCell::new(None),
            computer: Cell::new(false),
            sharing: Cell::new(false),
            dismissed: Cell::new(false),
            locked: Cell::new(None),
            trouble: RefCell::new(None),
            changed: RefCell::new(None),
            books_back: RefCell::new(None),
        });
        USB.with_borrow_mut(|u| *u = Some(Rc::clone(&usb)));
        usb
    }

    /// Use these components from now on.
    pub fn set_ui(&self, ui: Ui) {
        *self.ui.borrow_mut() = ui;
    }

    /// Settings redraws when something changes.
    pub fn on_changed(&self, f: Callback) {
        self.changed.replace(Some(f));
    }

    /// The Library looks again when a computer gives the books back.
    pub fn on_books_back(&self, f: Callback) {
        self.books_back.replace(Some(f));
    }

    /// Start looking for a computer. The port is set up once the compositor says whether
    /// Reading mode is locked.
    pub fn start(self: &Rc<Self>) {
        if !shown() {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(LOOK_EVERY, move || {
            let Some(s) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            s.look();
            glib::ControlFlow::Continue
        });
    }

    /// What is on now, and the address while USB Network is on.
    pub fn on(&self) -> Option<Function> {
        self.on.borrow().clone()
    }

    /// A computer is there.
    pub fn computer(&self) -> bool {
        self.computer.get()
    }

    /// What went wrong last, if anything.
    pub fn trouble(&self) -> Option<String> {
        self.trouble.borrow().clone()
    }

    /// The person chose in Settings.
    pub fn choose(self: &Rc<Self>, f: Function) {
        if let Some(p) = crate::settings::path() {
            let _ = crate::settings::save_text_value(&p, KEY, &f.name());
        }
        self.apply(f);
    }

    /// Reading mode locked or opened: while locked the port only charges, since anything else
    /// opens the books or the device to a computer (docs/25).
    pub fn set_locked(self: &Rc<Self>, locked: bool) {
        if self.locked.replace(Some(locked)) == Some(locked) || !shown() {
            return;
        }
        if locked {
            self.leave_computer();
            self.apply(Function::Charge);
        } else {
            self.apply(chosen());
        }
    }

    /// Ask the helper, then `then` with its exit status (0 is done) and what it printed.
    fn helper(args: &[&str], then: impl FnOnce(i32, String) + 'static) {
        if fake().is_some() {
            then(0, String::new());
            return;
        }
        let mut argv = vec![std::ffi::OsStr::new("pkexec"), std::ffi::OsStr::new(HELPER)]; // text-check: not for people (a program)
        argv.extend(args.iter().map(std::ffi::OsStr::new));
        match gio::Subprocess::newv(&argv, gio::SubprocessFlags::STDOUT_PIPE) {
            Err(_) => then(8, String::new()),
            Ok(p) => {
                let p2 = p.clone();
                p.communicate_utf8_async(None, gio::Cancellable::NONE, move |r| {
                    let out = r.ok().and_then(|(o, _)| o).map(|o| o.to_string());
                    let status = if p2.has_exited() { p2.exit_status() } else { 8 };
                    then(status, out.unwrap_or_default());
                });
            }
        }
    }

    fn apply(self: &Rc<Self>, f: Function) {
        if self.locked.get() != Some(false) && f != Function::Charge {
            return;
        }
        let name = f.name();
        let mut args: Vec<String> = if f == Function::Charge {
            vec!["charge".into()] // text-check: not for people (a command)
        } else {
            vec!["use".into(), name] // text-check: not for people (a command)
        };
        if f == Function::Mtp {
            args.extend(
                crate::sources::book_folders()
                    .into_iter()
                    .filter(|p| p.is_dir())
                    .map(|p| p.to_string_lossy().into_owned()),
            );
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.stop_tablet();
        let weak = Rc::downgrade(self);
        Self::helper(&refs, move |status, out| {
            let Some(s) = weak.upgrade() else { return };
            if status == 0 {
                s.trouble.replace(None);
                if f == Function::Tablet {
                    let dev = out.trim().to_owned();
                    s.tablet.replace((!dev.is_empty()).then_some(dev));
                }
                s.on.replace(Some(f));
            } else {
                let t = &s.text;
                s.trouble.replace(Some(match status {
                    9 => tr!(t, "shell-usb-cannot-here"),
                    7 | 126 | 127 => tr!(t, "shell-usb-not-allowed"),
                    _ => tr!(t, "shell-usb-failed"),
                }));
                s.on.replace(None);
            }
            s.computer.set(false);
            s.look();
            s.tell();
        });
    }

    fn tell(&self) {
        let f = self.changed.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// Look at the port: a computer came or went.
    fn look(self: &Rc<Self>) {
        let now = match fake() {
            Some(v) => v == "configured", // text-check: not for people (a kernel state)
            None => koreink_usb::controller_state().as_deref() == Some("configured"), // text-check: not for people (a kernel state)
        };
        if now == self.computer.replace(now) {
            return;
        }
        if now {
            self.dismissed.set(false);
            self.came();
        } else {
            self.leave_computer();
        }
        self.tell();
    }

    fn came(self: &Rc<Self>) {
        match self.on() {
            Some(Function::MassStorage) => {
                let weak = Rc::downgrade(self);
                Self::helper(&["share-books"], move |status, _| {
                    let Some(s) = weak.upgrade() else { return };
                    if status == 0 {
                        s.sharing.set(true);
                        s.show_books();
                    } else {
                        let t = &s.text;
                        crate::notify::own(
                            &tr!(t, "shell-usb-books-busy"),
                            &tr!(t, "shell-usb-books-busy-text"),
                        );
                    }
                });
            }
            Some(Function::Tablet) => self.start_tablet(),
            _ => {}
        }
    }

    /// The computer went away, or Reading mode locked: take the books back, stop the pen.
    fn leave_computer(self: &Rc<Self>) {
        self.stop_tablet();
        self.window.set_visible(false);
        if self.sharing.replace(false) {
            let weak = Rc::downgrade(self);
            Self::helper(&["unshare-books"], move |_, _| {
                if let Some(s) = weak.upgrade() {
                    s.books_back();
                }
            });
        } else if self.on() == Some(Function::Mtp) {
            // The computer may have added or removed books.
            self.books_back();
        }
    }

    fn books_back(&self) {
        let f = self.books_back.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    fn start_tablet(self: &Rc<Self>) {
        let dev = self.tablet.borrow().clone();
        if let Some(dev) = dev
            && fake().is_none()
        {
            let _ = crate::control::send(
                &json!({"cmd": "pen-out", "path": dev, "ratio": f64::from(ratio_milli()) / 1000.0}),
            );
        }
        self.show_tablet();
    }

    fn stop_tablet(&self) {
        if self.window.is_visible() || self.tablet.borrow().is_some() {
            let _ = crate::control::send(&json!({"cmd": "pen-out"}));
        }
    }

    /// "Your books are on the computer", with Done.
    fn show_books(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        page.add_css_class("ki-page");
        page.set_valign(gtk4::Align::Center);
        let icon = ui.icon("usb", 12.0);
        page.append(&icon);
        for (words, heading) in [
            (tr!(t, "shell-usb-books-title"), true),
            (tr!(t, "shell-usb-books-text"), false),
        ] {
            let l = if heading {
                ui.heading(&words)
            } else {
                ui.paragraph(&words)
            };
            l.set_justify(gtk4::Justification::Center);
            l.set_halign(gtk4::Align::Center);
            l.set_xalign(0.5);
            l.set_max_width_chars(40);
            page.append(&l);
        }
        let done = ui.button(&tr!(t, "shell-usb-done"), true);
        done.set_halign(gtk4::Align::Center);
        let weak = Rc::downgrade(self);
        done.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.dismissed.set(true);
                s.leave_computer();
            }
        });
        page.append(&done);
        page.set_vexpand(true);
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.add_css_class("ki-page");
        outer.set_vexpand(true);
        outer.append(&page);
        self.window.set_child(Some(&outer));
        self.window.present();
    }

    /// The drawing tablet's page: the computer's screen shape marked, its shapes, and Done.
    /// The shape fills the page as the compositor maps it (`koreink_usb::tablet_point`).
    fn show_tablet(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let now = ratio_milli();
        let overlay = gtk4::Overlay::new();
        let shape = gtk4::AspectFrame::new(0.5, 0.5, now as f32 / 1000.0, false);
        let area = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        area.add_css_class("ki-tablet-area");
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_accessible_role(gtk4::AccessibleRole::Presentation);
        shape.set_child(Some(&area));
        overlay.set_child(Some(&shape));

        let top = ui.paragraph(&tr!(t, "shell-usb-tablet-drawing"));
        top.set_valign(gtk4::Align::Start);
        top.set_halign(gtk4::Align::Center);
        top.add_css_class("ki-tablet-label");
        overlay.add_overlay(&top);

        let bottom = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        bottom.set_valign(gtk4::Align::End);
        bottom.set_halign(gtk4::Align::Center);
        bottom.add_css_class("ki-tablet-label");
        let shapes = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        shapes.set_halign(gtk4::Align::Center);
        let label = gtk4::Label::new(Some(&tr!(t, "shell-usb-tablet-shape")));
        label.set_wrap(false);
        shapes.append(&label);
        for r in RATIOS {
            // Kept left to right, so 16:9 does not read 9:16 in a right-to-left language.
            let words = format!(
                "\u{2066}{}\u{2069}",
                tr!(t, "shell-usb-tablet-ratio", width = r.0, height = r.1)
            );
            let b = ui.button(&words, milli(r) == now);
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                let Some(s) = weak.upgrade() else { return };
                if let Some(p) = crate::settings::path() {
                    let _ = crate::settings::save_text_value(&p, RATIO_KEY, &milli(r).to_string());
                }
                s.start_tablet();
            });
            shapes.append(&b);
        }
        bottom.append(&shapes);
        let done = ui.button(&tr!(t, "shell-usb-done"), true);
        done.set_halign(gtk4::Align::Center);
        let weak = Rc::downgrade(self);
        done.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.dismissed.set(true);
                s.stop_tablet();
                s.window.set_visible(false);
            }
        });
        bottom.append(&done);
        overlay.add_overlay(&bottom);
        self.window.set_child(Some(&overlay));
        self.window.present();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ratios_in_thousandths() {
        assert_eq!(super::milli((16, 9)), 1778);
        assert_eq!(super::milli((4, 3)), 1333);
        assert_eq!(super::milli((3, 2)), 1500);
    }
}
