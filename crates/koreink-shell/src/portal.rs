// SPDX-License-Identifier: MIT OR Apache-2.0
//! Wi-Fi with a sign-in page (docs/18, `WifiSignIn.png`). NetworkManager notices when a network
//! shows its own page before it lets anything through; the shell then asks "Sign in to Harbor
//! Cafe" and opens the page in the default browser. When NetworkManager finds the internet, it
//! says so and offers the way back. In Reading mode the browser is locked, so the PIN comes first.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gtk4::gio;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};

use crate::ui::Ui;
use crate::wifi::Connectivity;

/// Opened when NetworkManager gives no plain `http` address of its own: any such address works,
/// since the network answers it with its page. This one is kept by IANA for examples.
pub const FALLBACK_ADDRESS: &str = "http://example.com/"; // text-check: not for people (an address)

/// Opens the Unlock page, then does what it is given once unlocked.
pub type Unlock = Rc<dyn Fn(Box<dyn FnOnce()>)>;

/// What to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Ask to sign in to this network.
    Ask(String),
    /// Signed in: online now.
    Online(String),
    /// Nothing to say any more.
    Hide,
}

/// What has been asked and answered, network by network.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watch {
    /// The network the question is showing for.
    asking: Option<String>,
    /// The network whose page was opened, waiting to be online.
    opened: Option<String>,
    /// The network answered with Not now: not asked again until another network is used.
    not_now: Option<String>,
}

impl Watch {
    /// NetworkManager changed: the network in use, if any, and what it reaches.
    pub fn update(&mut self, network: Option<String>, c: Connectivity) -> Option<Act> {
        let Some(net) = network else {
            let showing = self.asking.is_some();
            *self = Watch::default();
            return showing.then_some(Act::Hide);
        };
        if self.not_now.as_ref().is_some_and(|n| *n != net) {
            self.not_now = None;
        }
        match c {
            Connectivity::Portal => {
                if self.not_now.as_ref() == Some(&net)
                    || self.asking.as_ref() == Some(&net)
                    || self.opened.as_ref() == Some(&net)
                {
                    return None;
                }
                self.opened = None;
                self.asking = Some(net.clone());
                Some(Act::Ask(net))
            }
            Connectivity::Full => {
                if self.opened.as_ref() == Some(&net) {
                    self.opened = None;
                    return Some(Act::Online(net));
                }
                let showing = self.asking.take().is_some();
                showing.then_some(Act::Hide)
            }
            // Not known yet, or a network without the internet: wait for NetworkManager.
            _ => None,
        }
    }

    /// The person chose Not now.
    pub fn not_now(&mut self) {
        self.not_now = self.asking.take();
    }

    /// The page was opened for the network asked about.
    pub fn opened(&mut self) {
        self.opened = self.asking.take();
    }

    /// The question is asked again, as from Settings > Wi-Fi.
    pub fn ask_again(&mut self, network: &str) -> Act {
        self.not_now = None;
        self.opened = None;
        self.asking = Some(network.to_owned());
        Act::Ask(network.to_owned())
    }
}

thread_local! {
    static SHOWN: RefCell<Weak<SignIn>> = const { RefCell::new(Weak::new()) };
}

/// Ask again for the network in use, as from Settings > Wi-Fi.
pub fn ask_again() {
    if let Some(s) = SHOWN.with(|s| s.borrow().upgrade()) {
        s.again();
    }
}

/// The question, the way back, and what was asked.
pub struct SignIn {
    text: Rc<Text>,
    window: gtk4::ApplicationWindow,
    ui: RefCell<Ui>,
    watch: RefCell<Watch>,
    /// Keeps NetworkManager's changes coming.
    listening: RefCell<Option<gio::SignalSubscription>>,
    /// Opens Home's Unlock page, then calls its argument once unlocked.
    unlock: RefCell<Option<Unlock>>,
    /// Brings Kore Ink back in front of the browser.
    back: RefCell<Option<Rc<dyn Fn()>>>,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("watch", &self.watch.borrow())
            .finish_non_exhaustive()
    }
}

impl SignIn {
    /// The window, not shown yet, and listening to NetworkManager when there is Wi-Fi.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<SignIn> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-portal-window"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.add_css_class("ki-see-through");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-wifi-sign-in"));
        // Anchored to the sides only, so it sits in the middle of the screen, as drawn.
        for edge in [Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        let s = Rc::new(SignIn {
            text,
            window,
            ui: RefCell::new(ui),
            watch: RefCell::new(Watch::default()),
            listening: RefCell::new(None),
            unlock: RefCell::new(None),
            back: RefCell::new(None),
        });
        SHOWN.with(|w| *w.borrow_mut() = Rc::downgrade(&s));
        if let Some(wifi) = crate::wifi::Wifi::find() {
            let weak = Rc::downgrade(&s);
            let sub = wifi.watch(move || {
                if let Some(s) = weak.upgrade() {
                    s.check();
                }
            });
            s.listening.replace(Some(sub));
            s.check();
        }
        s
    }

    /// Use these components from now on.
    pub fn set_ui(&self, ui: Ui) {
        *self.ui.borrow_mut() = ui;
    }

    /// How to unlock first in Reading mode.
    pub fn on_unlock(&self, f: Unlock) {
        self.unlock.replace(Some(f));
    }

    /// How to bring Kore Ink back.
    pub fn on_back(&self, f: Rc<dyn Fn()>) {
        self.back.replace(Some(f));
    }

    /// Read NetworkManager again and show what is new.
    pub fn check(self: &Rc<Self>) {
        let Some(wifi) = crate::wifi::Wifi::find() else {
            return;
        };
        let act = self
            .watch
            .borrow_mut()
            .update(wifi.connected(), wifi.connectivity());
        if let Some(act) = act {
            self.show(&act);
        }
    }

    fn again(self: &Rc<Self>) {
        let Some(net) = crate::wifi::Wifi::find().and_then(|w| w.connected()) else {
            return;
        };
        let act = self.watch.borrow_mut().ask_again(&net);
        self.show(&act);
    }

    fn show(self: &Rc<Self>, act: &Act) {
        let t = &self.text;
        match act {
            Act::Hide => self.window.set_visible(false),
            Act::Ask(net) => self.card(
                &tr!(t, "shell-portal-title", network = net.as_str()),
                &tr!(t, "shell-portal-text"),
                &[
                    (tr!(t, "shell-portal-not-now"), Button::NotNow),
                    (tr!(t, "shell-portal-open"), Button::Open),
                ],
            ),
            Act::Online(net) => self.card(
                &tr!(t, "shell-portal-online-title", network = net.as_str()),
                &tr!(t, "shell-portal-online-text"),
                &[
                    (tr!(t, "shell-portal-stay"), Button::Close),
                    (tr!(t, "shell-portal-back"), Button::Back),
                ],
            ),
        }
    }

    /// The card, with its buttons: the last is the main one.
    fn card(self: &Rc<Self>, title: &str, line: &str, buttons_: &[(String, Button)]) {
        let ui = self.ui.borrow().clone();
        let gap = ui.tokens.gap as i32;
        let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        box_.add_css_class("ki-message");
        box_.set_accessible_role(gtk4::AccessibleRole::AlertDialog);
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        let icon = ui.icon("wifi-high", 8.0);
        icon.set_valign(gtk4::Align::Center);
        top.append(&icon);
        let heading = ui.heading(title);
        heading.set_css_classes(&["ki-message-title"]);
        heading.set_xalign(0.0);
        heading.set_hexpand(true);
        heading.set_wrap(true);
        top.append(&heading);
        box_.append(&top);
        let l = ui.paragraph(line);
        l.set_xalign(0.0);
        box_.append(&l);
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        buttons.set_homogeneous(true);
        for (i, (name, what)) in buttons_.iter().enumerate() {
            let b = ui.button(name, i + 1 == buttons_.len());
            let what = *what;
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.pressed(what);
                }
            });
            buttons.append(&b);
        }
        box_.append(&buttons);
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.add_css_class("ki-page");
        outer.append(&box_);
        self.window.set_child(Some(&outer));
        self.window.present();
    }

    fn pressed(self: &Rc<Self>, what: Button) {
        match what {
            Button::NotNow => {
                self.watch.borrow_mut().not_now();
                self.window.set_visible(false);
            }
            Button::Close => self.window.set_visible(false),
            Button::Back => {
                self.window.set_visible(false);
                let f = self.back.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            }
            Button::Open => {
                let Some(browser) = gio::AppInfo::default_for_uri_scheme("http") else {
                    self.no_browser();
                    return;
                };
                self.window.set_visible(false);
                let weak = Rc::downgrade(self);
                let open = move || {
                    if let Some(s) = weak.upgrade() {
                        s.open(&browser);
                    }
                };
                let unlock = self.unlock.borrow().clone();
                match unlock {
                    // In Reading mode the browser is locked: the PIN first (docs/18).
                    Some(f) if crate::people::locked() => f(Box::new(open)),
                    _ => open(),
                }
            }
        }
    }

    fn open(self: &Rc<Self>, browser: &gio::AppInfo) {
        let address = crate::wifi::Wifi::find()
            .and_then(|w| w.check_address())
            .unwrap_or_else(|| FALLBACK_ADDRESS.to_owned());
        self.watch.borrow_mut().opened();
        if crate::launch::launch_address(browser, &address).is_err() {
            self.no_browser();
        }
        // The page may already have let us through.
        self.check();
    }

    fn no_browser(self: &Rc<Self>) {
        let t = &self.text;
        let net = crate::wifi::Wifi::find()
            .and_then(|w| w.connected())
            .unwrap_or_default();
        self.watch.borrow_mut().not_now();
        self.card(
            &tr!(t, "shell-portal-title", network = net.as_str()),
            &tr!(t, "shell-portal-no-browser"),
            &[(tr!(t, "shell-portal-ok"), Button::Close)],
        );
    }
}

/// The buttons on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    NotNow,
    Open,
    Close,
    Back,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cafe() -> Option<String> {
        Some("Harbor Cafe".into())
    }

    #[test]
    fn a_sign_in_page_is_asked_about_once_then_online_is_told() {
        let mut w = Watch::default();
        assert_eq!(w.update(cafe(), Connectivity::Unknown), None);
        assert_eq!(
            w.update(cafe(), Connectivity::Portal),
            Some(Act::Ask("Harbor Cafe".into()))
        );
        assert_eq!(w.update(cafe(), Connectivity::Portal), None, "asked once");
        w.opened();
        assert_eq!(w.update(cafe(), Connectivity::Portal), None, "page is open");
        assert_eq!(
            w.update(cafe(), Connectivity::Full),
            Some(Act::Online("Harbor Cafe".into()))
        );
        assert_eq!(w.update(cafe(), Connectivity::Full), None);
    }

    #[test]
    fn not_now_lasts_until_another_network() {
        let mut w = Watch::default();
        w.update(cafe(), Connectivity::Portal);
        w.not_now();
        assert_eq!(w.update(cafe(), Connectivity::Portal), None);
        assert_eq!(w.update(None, Connectivity::None), None);
        assert_eq!(
            w.update(cafe(), Connectivity::Portal),
            Some(Act::Ask("Harbor Cafe".into())),
            "leaving and joining again asks again"
        );
        w.not_now();
        assert_eq!(
            w.update(Some("Pier Library".into()), Connectivity::Portal),
            Some(Act::Ask("Pier Library".into()))
        );
        assert_eq!(w.ask_again("Pier Library"), Act::Ask("Pier Library".into()));
    }

    #[test]
    fn the_question_goes_when_the_network_lets_us_through_or_goes() {
        let mut w = Watch::default();
        w.update(cafe(), Connectivity::Portal);
        assert_eq!(w.update(cafe(), Connectivity::Full), Some(Act::Hide));
        w.update(cafe(), Connectivity::Portal);
        assert_eq!(w.update(None, Connectivity::None), Some(Act::Hide));
    }
}
