// SPDX-License-Identifier: MIT OR Apache-2.0
//! Low battery (docs/04, "Low battery"): a notice at First and again at Again, each once until
//! the device has been charged, and turning off at 3%, which cannot be switched off.
//!
//! The notice covers the bottom of the screen, never the whole page, as in the design's Low
//! battery picture: Change This opens Settings > Sleep and Battery, Keep Reading closes it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};

use crate::power::Battery;
use crate::sleep::SleepSettings;
use crate::ui::Ui;

/// At or below this, the device turns off.
pub const TURN_OFF_AT: u8 = 3;

/// What a new battery reading asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Show the notice: the battery's percent, and the level of the next notice, if any.
    Tell { percent: u8, next: Option<u8> },
    /// Turn off now.
    TurnOff,
}

/// Which notices were shown since the device was last charged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Told {
    first: bool,
    again: bool,
}

impl Told {
    /// What `b` asks for, with the settings `s`.
    pub fn check(&mut self, b: Battery, s: &SleepSettings) -> Option<Act> {
        if b.charging {
            *self = Told::default();
            return None;
        }
        if b.percent <= TURN_OFF_AT {
            return Some(Act::TurnOff);
        }
        if !s.low_on {
            return None;
        }
        if b.percent <= s.low_again && !self.again {
            self.again = true;
            self.first = true;
            return Some(Act::Tell {
                percent: b.percent,
                next: None,
            });
        }
        if b.percent <= s.low_first && !self.first {
            self.first = true;
            return Some(Act::Tell {
                percent: b.percent,
                next: Some(s.low_again),
            });
        }
        None
    }
}

/// The notice window and what was told.
pub struct LowBattery {
    text: Rc<Text>,
    window: gtk4::ApplicationWindow,
    told: Cell<Told>,
    ui: RefCell<Ui>,
    /// Opens Settings > Sleep and Battery.
    change: RefCell<Option<Rc<dyn Fn()>>>,
}

impl std::fmt::Debug for LowBattery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LowBattery")
            .field("told", &self.told.get())
            .finish_non_exhaustive()
    }
}

impl LowBattery {
    /// The notice, not shown yet.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<LowBattery> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-battery-title-window"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.add_css_class("ki-see-through");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-low-battery"));
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        Rc::new(LowBattery {
            text,
            window,
            told: Cell::new(Told::default()),
            ui: RefCell::new(ui),
            change: RefCell::new(None),
        })
    }

    /// Use these components from now on.
    pub fn set_ui(&self, ui: Ui) {
        *self.ui.borrow_mut() = ui;
    }

    /// What Change This does.
    pub fn on_change(&self, f: Rc<dyn Fn()>) {
        self.change.replace(Some(f));
    }

    /// A new reading: show the notice, or say to turn off.
    pub fn check(self: &Rc<Self>, b: Battery, s: &SleepSettings) -> Option<Act> {
        let mut told = self.told.get();
        let act = told.check(b, s);
        self.told.set(told);
        match act {
            Some(Act::Tell { percent, next }) => {
                self.show(percent, next);
                None
            }
            other => other,
        }
    }

    fn show(self: &Rc<Self>, percent: u8, next: Option<u8>) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        box_.add_css_class("ki-message");
        box_.set_accessible_role(gtk4::AccessibleRole::AlertDialog);
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        let icon = ui.icon("battery-low", 8.0);
        icon.set_valign(gtk4::Align::Center);
        top.append(&icon);
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 / 2);
        words.set_hexpand(true);
        let title = ui.heading(&tr!(t, "shell-battery-title", percent = u32::from(percent)));
        title.set_css_classes(&["ki-message-title"]);
        title.set_xalign(0.0);
        words.append(&title);
        let line = match next {
            Some(again) => tr!(t, "shell-battery-soon-again", again = u32::from(again)),
            None => tr!(t, "shell-battery-soon"),
        };
        let l = ui.paragraph(&line);
        l.set_xalign(0.0);
        words.append(&l);
        top.append(&words);
        box_.append(&top);
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        let change = ui.button(&tr!(t, "shell-battery-change"), false);
        let keep = ui.button(&tr!(t, "shell-battery-keep"), true);
        let weak = Rc::downgrade(self);
        change.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.window.set_visible(false);
                let f = s.change.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            }
        });
        let weak = Rc::downgrade(self);
        keep.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.window.set_visible(false);
            }
        });
        buttons.append(&change);
        buttons.append(&keep);
        box_.append(&buttons);
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.add_css_class("ki-page");
        outer.append(&box_);
        self.window.set_child(Some(&outer));
        self.window.present();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(percent: u8) -> Battery {
        Battery {
            percent,
            charging: false,
        }
    }

    #[test]
    fn each_notice_once_until_charged() {
        let s = SleepSettings::default();
        let mut t = Told::default();
        assert_eq!(t.check(at(50), &s), None);
        assert_eq!(
            t.check(at(20), &s),
            Some(Act::Tell {
                percent: 20,
                next: Some(10)
            })
        );
        assert_eq!(t.check(at(19), &s), None);
        assert_eq!(
            t.check(at(10), &s),
            Some(Act::Tell {
                percent: 10,
                next: None
            })
        );
        assert_eq!(t.check(at(8), &s), None);
        assert_eq!(t.check(at(3), &s), Some(Act::TurnOff));
        assert_eq!(
            t.check(
                Battery {
                    percent: 4,
                    charging: true
                },
                &s
            ),
            None
        );
        assert!(matches!(t.check(at(18), &s), Some(Act::Tell { .. })));
    }

    #[test]
    fn off_still_turns_off_at_three() {
        let s = SleepSettings {
            low_on: false,
            ..SleepSettings::default()
        };
        let mut t = Told::default();
        assert_eq!(t.check(at(15), &s), None);
        assert_eq!(t.check(at(2), &s), Some(Act::TurnOff));
    }

    #[test]
    fn below_both_at_once_tells_once() {
        let s = SleepSettings::default();
        let mut t = Told::default();
        assert!(matches!(
            t.check(at(7), &s),
            Some(Act::Tell { next: None, .. })
        ));
        assert_eq!(t.check(at(6), &s), None);
    }
}
