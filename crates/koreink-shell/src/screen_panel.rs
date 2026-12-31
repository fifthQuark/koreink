// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Screen panel (docs/10, "Screen panel"; docs/design `ScreenPanel`): over the bottom of any
//! app, so the page stays visible. Refresh mode, color mode, contrast, color strength, a full
//! clean every few pages, for the app in front or for all apps. Color rows show only on color
//! panels. The compositor does the work (docs/01 `set-mode`, `set-tone`, `set-clean-every`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use serde_json::{Value, json};

use crate::control::State;
use crate::shell::send;
use crate::ui::Ui;

/// The refresh modes, as the compositor names them, in the order shown.
const MODES: [&str; 4] = ["quality", "auto", "fast", "fastest"];
/// The color modes.
const TONES: [&str; 3] = ["natural", "vivid", "gray"];
/// The sizes an app can have of its own, in percent of everything else (D102).
const APP_SIZES: [u32; 11] = [70, 80, 90, 100, 115, 130, 150, 175, 200, 250, 300];
/// The choices for a full clean every N pages; 0 is off.
const CLEAN_EVERY: [u32; 10] = [0, 4, 6, 8, 10, 12, 16, 20, 30, 50];
/// The panel's layer surface.
pub const NAMESPACE: &str = "koreink-screen-panel";
/// A slider sends its value this long after it stops moving.
const SLIDER_SETTLES: Duration = Duration::from_millis(300);

/// The panel.
pub struct ScreenPanel {
    text: Rc<Text>,
    window: gtk4::ApplicationWindow,
    ui: RefCell<Ui>,
    state: RefCell<State>,
    /// Changes go to all apps rather than the one in front.
    all_apps: Cell<bool>,
    /// The latest slider round, so only the last value is sent.
    round: Cell<u64>,
}

impl std::fmt::Debug for ScreenPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenPanel")
            .field("all_apps", &self.all_apps.get())
            .finish_non_exhaustive()
    }
}

impl ScreenPanel {
    /// The panel, not shown yet.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<ScreenPanel> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-screen-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.add_css_class("ki-see-through");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some(NAMESPACE));
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        Rc::new(ScreenPanel {
            text,
            window,
            ui: RefCell::new(ui),
            state: RefCell::new(State::default()),
            all_apps: Cell::new(false),
            round: Cell::new(0),
        })
    }

    /// Use these components from now on.
    pub fn set_ui(self: &Rc<Self>, ui: Ui) {
        *self.ui.borrow_mut() = ui;
        if self.window.is_visible() {
            self.draw();
        }
    }

    /// True while shown.
    pub fn is_open(&self) -> bool {
        self.window.is_visible()
    }

    /// Show or hide the panel.
    pub fn toggle(self: &Rc<Self>) {
        if self.is_open() {
            self.window.set_visible(false);
        } else {
            self.draw();
            self.window.present();
        }
    }

    /// Hide the panel.
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// A new state from the compositor: shown at once while open.
    pub fn update(self: &Rc<Self>, s: &State) {
        let changed = *self.state.borrow() != *s;
        *self.state.borrow_mut() = s.clone();
        if changed && self.is_open() {
            self.draw();
        }
    }

    /// The app in front, unless it is the shell.
    fn app(&self) -> Option<String> {
        self.state
            .borrow()
            .focused_app
            .clone()
            .filter(|a| a != crate::shell::SHELL_APP_ID)
    }

    /// `cmd` with the app in front, when changes are for it alone.
    fn for_app(&self, mut cmd: Value) -> Value {
        if !self.all_apps.get()
            && let (Some(app), Some(o)) = (self.app(), cmd.as_object_mut())
        {
            o.insert("app_id".into(), json!(app));
        }
        cmd
    }

    /// The colors shown: the app's own under This App, where it has them, else those for all
    /// apps.
    fn tone_now(&self) -> (String, u8, u8) {
        let st = self.state.borrow();
        match &st.app_tone {
            Some(own) if !self.all_apps.get() && self.app().is_some() => own.clone(),
            _ => (st.tone.clone(), st.strength, st.contrast),
        }
    }

    fn set_tone(&self, tone: &str, strength: u8, contrast: u8) {
        let cmd = self.for_app(json!({
            "cmd": "set-tone", "value": tone, "strength": strength, "contrast": contrast,
        }));
        send(&self.text, &cmd);
    }

    /// A slider value, sent once the slider stops.
    fn later(self: &Rc<Self>, f: impl FnOnce(&ScreenPanel) + 'static) {
        let round = self.round.get() + 1;
        self.round.set(round);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(SLIDER_SETTLES, move || {
            if let Some(s) = weak.upgrade()
                && s.round.get() == round
            {
                f(&s);
            }
        });
    }

    fn draw(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let mut state = self.state.borrow().clone();
        // Under This App the panel shows the app's own settings, where it has them.
        if !self.all_apps.get() && self.app().is_some() {
            if let Some(m) = state.app_mode.clone() {
                state.mode = m;
            }
            if let Some((tone, strength, contrast)) = state.app_tone.clone() {
                state.tone = tone;
                state.strength = strength;
                state.contrast = contrast;
            }
        }
        let gap = ui.tokens.gap as i32;
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        col.add_css_class("ki-message");
        col.add_css_class("ki-screen-panel");

        // Screen, and Close.
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        let title = ui.heading(&tr!(t, "shell-screen-title"));
        title.set_css_classes(&["ki-message-title"]);
        title.set_hexpand(true);
        title.set_xalign(0.0);
        top.append(&title);
        let close = ui.icon_button("x", &tr!(t, "shell-screen-close"));
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.hide();
            }
        });
        top.append(&close);
        col.append(&top);

        // Refresh.
        let mode = MODES.iter().position(|m| *m == state.mode).unwrap_or(1);
        col.append(&heading_with_caption(
            &ui,
            &tr!(t, "shell-screen-refresh"),
            &match mode {
                0 => tr!(t, "shell-screen-crisp-about"),
                2 => tr!(t, "shell-screen-fast-about"),
                3 => tr!(t, "shell-screen-fastest-about"),
                _ => tr!(t, "shell-screen-balanced-about"),
            },
        ));
        let names = [
            tr!(t, "shell-screen-crisp"),
            tr!(t, "shell-screen-balanced"),
            tr!(t, "shell-screen-fast"),
            tr!(t, "shell-screen-fastest"),
        ];
        let seg = ui.segments(&names, mode);
        let weak = Rc::downgrade(self);
        each_button(&seg, move |i| {
            if let Some(s) = weak.upgrade() {
                let cmd = s.for_app(json!({"cmd": "set-mode", "value": MODES[i]}));
                send(&s.text, &cmd);
            }
        });
        col.append(&seg);

        // Pen drawing from the start, and the app's own size (D102).
        col.append(&self.pen_and_size(&ui, &state));

        // Color, on color panels.
        let tone_at = TONES.iter().position(|m| *m == state.tone).unwrap_or(0);
        if state.has_color() {
            col.append(&heading_with_caption(
                &ui,
                &tr!(t, "shell-screen-color"),
                &match tone_at {
                    1 => tr!(t, "shell-screen-vivid-about"),
                    2 => tr!(t, "shell-screen-gray-about"),
                    _ => tr!(t, "shell-screen-natural-about"),
                },
            ));
            let names = [
                tr!(t, "shell-screen-natural"),
                tr!(t, "shell-screen-vivid"),
                tr!(t, "shell-screen-gray"),
            ];
            let seg = ui.segments(&names, tone_at);
            let weak = Rc::downgrade(self);
            each_button(&seg, move |i| {
                if let Some(s) = weak.upgrade() {
                    let (_, strength, contrast) = s.tone_now();
                    s.set_tone(TONES[i], strength, contrast);
                }
            });
            col.append(&seg);
        }

        // Contrast, color strength, and a full clean every few pages.
        let group = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        group.add_css_class("ki-group");
        let weak = Rc::downgrade(self);
        let tone = TONES[tone_at];
        group.append(&ui.live_slider_row(
            "circle-half-fill",
            &tr!(t, "shell-screen-contrast"),
            state.contrast,
            move |p| {
                if let Some(s) = weak.upgrade() {
                    s.later(move |s| {
                        let (_, strength, _) = s.tone_now();
                        s.set_tone(tone, strength, p);
                    });
                }
            },
        ));
        if state.has_color() {
            let weak = Rc::downgrade(self);
            group.append(&ui.live_slider_row(
                "palette",
                &tr!(t, "shell-screen-strength"),
                state.strength,
                move |p| {
                    if let Some(s) = weak.upgrade() {
                        s.later(move |s| {
                            let (_, _, contrast) = s.tone_now();
                            s.set_tone(tone, p, contrast);
                        });
                    }
                },
            ));
        }
        let every = state.clean_every;
        let shown = if every == 0 {
            tr!(t, "shell-off")
        } else {
            tr!(t, "shell-screen-pages", count = every)
        };
        let row = ui.stepper_row(&tr!(t, "shell-screen-clean-every"), &shown);
        if let Some(stepper) = row.last_child() {
            let at = CLEAN_EVERY
                .iter()
                .position(|n| *n >= every)
                .unwrap_or(CLEAN_EVERY.len() - 1);
            for (button, to) in [
                (stepper.first_child(), at.checked_sub(1)),
                (
                    stepper.last_child(),
                    (at + 1 < CLEAN_EVERY.len()).then_some(at + 1),
                ),
            ] {
                let Some(b) = button.and_downcast::<gtk4::Button>() else {
                    continue;
                };
                b.set_sensitive(to.is_some());
                let text = self.text.clone();
                b.connect_clicked(move |_| {
                    if let Some(i) = to {
                        send(
                            &text,
                            &json!({"cmd": "set-clean-every", "value": CLEAN_EVERY[i]}),
                        );
                    }
                });
            }
        }
        group.append(&row);
        col.append(&group);

        // For the app in front, or for all apps.
        if let Some(app) = self.app() {
            let names = [
                tr!(t, "shell-screen-this-app"),
                tr!(t, "shell-screen-all-apps"),
            ];
            let seg = ui.segments(&names, usize::from(self.all_apps.get()));
            seg.set_tooltip_text(Some(&app));
            let weak = Rc::downgrade(self);
            each_button(&seg, move |i| {
                if let Some(s) = weak.upgrade() {
                    s.all_apps.set(i == 1);
                    s.draw();
                }
            });
            col.append(&seg);
        }
        self.window.set_child(Some(&col));
    }
}

impl ScreenPanel {
    /// Pen drawing for the app in front or for all apps, extra pen speed (D108), and, under This
    /// App, the app's own size (D102).
    fn pen_and_size(self: &Rc<Self>, ui: &Ui, state: &State) -> gtk4::Box {
        let t = &self.text;
        let group = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        group.add_css_class("ki-group");
        let app = self.app().filter(|_| !self.all_apps.get());
        let pen = match &app {
            Some(_) => state.app_pen.unwrap_or(state.pen),
            None => state.pen,
        };
        let row = ui.switch_row(&tr!(t, "shell-screen-pen"), pen);
        if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
            let weak = Rc::downgrade(self);
            sw.connect_toggled(move |sw| {
                if let Some(s) = weak.upgrade() {
                    let on = sw.is_active();
                    let app = s.app().filter(|_| !s.all_apps.get());
                    send(&s.text, &s.for_app(json!({"cmd": "set-pen", "value": on})));
                    if let Some(path) = crate::settings::path() {
                        let _ = crate::settings::save_app_pen(&path, app.as_deref(), on);
                    }
                }
            });
        }
        group.append(&row);
        // Extra speed for the pen costs battery, so it can be turned off (D108). It is for the
        // whole device: This App and All Apps show the same switch.
        let row = ui.switch_row(&tr!(t, "shell-screen-pen-boost"), state.pen_boost);
        if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
            let text = self.text.clone();
            sw.connect_toggled(move |sw| {
                let on = sw.is_active();
                send(&text, &json!({"cmd": "set-pen-boost", "value": on}));
                if let Some(path) = crate::settings::path() {
                    let _ = crate::settings::save_pen_boost(&path, on);
                }
            });
        }
        group.append(&row);
        if let Some(app) = app {
            let size = if state.app_size > 0.0 {
                state.app_size
            } else {
                1.0
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0.5 to 3, as the compositor sends it"
            )]
            let percent = (size * 100.0).round() as u32;
            let row = ui.stepper_row(
                &tr!(t, "shell-screen-app-size"),
                &tr!(t, "shell-percent", value = percent),
            );
            if let Some(stepper) = row.last_child() {
                let at = APP_SIZES
                    .iter()
                    .position(|n| *n >= percent)
                    .unwrap_or(APP_SIZES.len() - 1);
                for (button, to) in [
                    (stepper.first_child(), at.checked_sub(1)),
                    (
                        stepper.last_child(),
                        (at + 1 < APP_SIZES.len()).then_some(at + 1),
                    ),
                ] {
                    let Some(b) = button.and_downcast::<gtk4::Button>() else {
                        continue;
                    };
                    b.set_sensitive(to.is_some());
                    let text = self.text.clone();
                    let app = app.clone();
                    b.connect_clicked(move |_| {
                        if let Some(i) = to {
                            let p = APP_SIZES[i];
                            send(
                                &text,
                                &json!({
                                    "cmd": "set-app-size",
                                    "app_id": app,
                                    "scale": f64::from(p) / 100.0,
                                }),
                            );
                            if let Some(path) = crate::settings::path() {
                                let _ = crate::settings::save_app_size(&path, &app, p);
                            }
                        }
                    });
                }
            }
            group.append(&row);
            // Drawing with the GPU, where there is one that works (D109). An app takes it up when
            // it is started, as the name says.
            if let (Some(fast), Some(path)) = (crate::launch::gpu_found(), crate::settings::path())
            {
                let on = crate::launch::uses_gpu(&app, fast, &crate::settings::app_gpu(&path));
                let row = ui.switch_row(&tr!(t, "shell-screen-gpu"), on);
                if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                    sw.connect_toggled(move |sw| {
                        let _ = crate::settings::save_app_gpu(&path, &app, sw.is_active());
                    });
                }
                group.append(&row);
            }
        }
        group
    }
}

/// A heading with a short caption at the other end, as in the design.
fn heading_with_caption(ui: &Ui, heading: &str, caption: &str) -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
    let h = ui.heading(heading);
    h.set_hexpand(true);
    h.set_xalign(0.0);
    row.append(&h);
    let c = ui.text_label(caption);
    c.set_xalign(1.0);
    row.append(&c);
    row
}

/// Call `pick` with the index of the segment pressed.
fn each_button(seg: &gtk4::Box, pick: impl Fn(usize) + 'static) {
    let pick = Rc::new(pick);
    let mut c = seg.first_child();
    let mut i = 0;
    while let Some(w) = c {
        c = w.next_sibling();
        if let Ok(b) = w.downcast::<gtk4::Button>() {
            let pick = Rc::clone(&pick);
            b.connect_clicked(move |_| pick(i));
        }
        i += 1;
    }
}
